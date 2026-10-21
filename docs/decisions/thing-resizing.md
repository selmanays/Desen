---
type: decision
status: current
scope: core
---

# Thing yeniden boyutlandırma

Boyutlandırma gerçek yerleşmiş geometriyi kullanır; görünür kontrolleri tasarım üretir. Bu karar oran, iptal ve scroll sınırını açıklar. Sonraki platform ve rotate desteği için [güncel kapsamı](../engine-scope.md) oku.

## Kurucunun isteği

Boyutlandırma genel Desen property'leriyle kurulmalı. Oran kilitliyken orantılı, aksi halde serbest olmalı. İç Thing'ler mevcut layout'a uymalı. Köşe tutamaçları App'in kendi tasarımında görünmeli; engine veya App backend'i onları gizlice üretmemeli.

## Genel davranış

`manipulation.resizable` zaten dilde var; eksik engine uygulaması tamamlanır. Yeni `lock-aspect-ratio` boolean'ı jest başlangıcında ölçülen gerçek oranı korur. Numeric `geometry.size.aspect-ratio` yalnız fit boyutunu türetmeye devam eder; anlamı değiştirilmez. Sıfır boyuttan oran üretmek yerine genel R7005 diagnostic'i bildirilir.

M1 korunur: engine olay ve koordinat bildirir, geometry'yi tasarım yazar. App'in seçim template'i kenar/köşe bölgelerini ve küçük görünür kutucukları tanımlar; body passthrough kalır. Açık resize/rotate zone'larının hit alanı, body passthrough'dan bağımsızdır. Bu genel ayrım schema/03 ve 06 §4.12'ye yazılır; isim/rol veya App koşulu yoktur.

## Belge ve yerleşim

App geçici belgeyi genel komutlarla çizer; bırakınca sonucu belgeye geçirir, iptalde başlangıç belgesi kalır. Karşı kenarın konumu, istenen boyuttan değil gerçek yerleşmiş boyut farkından türetilir. Böylece G10 min/max hesabı App'te tekrar yazılmaz. Son release yeni bir hareket taşıyorsa ölçüm henüz önceki pass'e ait olabilir. App son ölçümünü ve aynı belge/seçim/page kaydını tutar; mevcut `logic.when` layout checkpoint'inde ölçüm değişince konumu tamamlar, başka düzenlemede kaydı bırakır. Input ve resize.end sırası değiştirilmez. Page placement, child geometry ve template sunum konumu kendi veri modellerini korur. Width/height yazımı mevcut `fill`/`fit` ifadesini açık boyuta çevirebilir; iptal bunu geri alır. Children'ın satırları ölçeklenmez veya değiştirilmez. Flow, büyüme/küçülme, yüzde, fill/fit, padding ve hizalama olağan layout'ta tekrar çözülür.

G10 min/max yerleşimde son yetkili sınırdır; kilit bu kuralı kaldırmaz. Çelişen min/max bir oranı imkânsız kılarsa geometry önceliği korunur. Bu teknik sınır, kurucunun yeni bir ürün kararı verdiği şeklinde kaydedilmez. Rotate jesti, çoklu seçim, undo ve touch bu aşamanın kapsamı değildir.

## Komut hazırlama maliyeti

Her komut aynı belgeyi yeniden hazırlıyordu. Aktif ve tamamlanan boyutlandırma aynı saf ölçüm ifadesini paylaşır. Genel `run-command`, yalnız tam aynı değişmez belge girdisi için hazırlanan document ve checker sonucunu dört girişli önbellekte tutar; kendi ürettiği sonucu da sonraki komut için hazır bırakır. Her çağrının page ve selection argümanları yeniden uygulanır. Yeni veya farklı yazılmış girdi doğrulanır; diagnostic, canonical byte maliyeti ve bütçe değişmez. Genel tür dönüşümü bütün alanları doğruladıktan sonra, yalnız alan sırası ve içerik de değişmemişse mevcut değeri korur. Projection, eksik optional alan ve gerçek dönüşümler aynı şekilde yeni değer üretir. App adı veya rolü bu yollarda kullanılmaz.

## Ortak scroll yüzeyi

Seçim tutamacı, düzenlenen Thing'in aynı scroll yüzeyindeki kardeşidir. Yalnız jest sahibinin alt ağacında anchoring'i durdurmak, iç scroller'ın boyut/konum değişimini geri almasına yol açıyordu. Genel S13 sınırı bu yüzden en yakın ancestor scroll yüzeyinin tüm alt ağacını kapsar. Jest ve son/iptal layout'u boyunca yalnız otomatik anchoring telafisi durur; açık scroll/zoom, autoscroll, clamp ve olağan yerleşim sürer. Bağımsız scroll yüzeyleri etkilenmez; jest sonrasında olağan içerik değişimleri yeniden anchoring kullanır. Bu teknik tercih, yeni bir kurucu ürün kararı veya App'e özel koşul değildir.

İlk doğrulama dikdörtgen geometri ve scroller zoom’u ile yapıldı. Köşeden döndürme çalışması `rotate.z`, iki boyutlu scale/skew, translate ve origin aktarımını tamamlar; seçim template’i gerçek dönüşü izler. Üç boyutlu tilt/perspective ve touch rotasyonu bu çalışmanın kapsamı değildir.

App'in hız ölçümleri 16 Ekim'den beri takip edilmez; döndürmenin doğruluğu işlev testleriyle sınanır.
