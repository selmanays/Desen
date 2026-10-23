---
type: decision
status: current
scope: core
---

# Desen App kaynak sınırı

4 Ekim 2026'da kurucu, Playground/editörün ürün adını **Desen App** olarak belirledi. App mimariyi doğrulayan sıradan Desen tasarımıdır; tasarımcı aynı araçlarla bu editörü veya daha gelişmişini kurabilmelidir. 21 Ekim'deki [kaynak/storage kararı](source-and-knowledge-architecture.md) eski fiziksel yerleşimin yerini alır; bu ürün sınırını korur.

App'in tüketici repo kökü `apps/desen-app/` olur. Yayımlanmış arayüz `desen.package/`, geliştirici bağlantısı kardeş `bindings.json`, hesap/proje sunucusu `src/`, kabul testleri `tests/acceptance/`, ürün kasası `docs/` altındadır. Düzenlenebilir kaynak ve kalıcı history backend storage'ındaki hesap projesidir. Save → Publish → normal pull ilişkisi [sahiplik kararında](source-and-knowledge-architecture.md) tanımlıdır.

`crates/` genel dil, engine, renderer, shell, ortak agent hattı, CLI ve store alanıdır. Ürün kodu App'i veya başka bir tüketici uygulamayı içe almaz. Core'un `editor` modülü bütün tasarımlar için belge düzenleme modelidir; App arayüzü değildir. Arayüz ve iş akışı sıradan `.dsn` tasarımında yazılır; genel bir yetenek gerekiyorsa spec ve genel uygulama birlikte geliştirilir.

App kabul testleri genel sistemin geliştirme tüketicisidir. App'e ait fixture ve beklentiler kendi test alanında kalır; genel shell sürücüsü yalnız açık test bağlamında bunları kullanır. Normal ürün build'i App testi veya tasarımını içermez. Genel testler uygulamaya ait isim, dosya sayısı veya UI düzenini ürün kuralına dönüştürmez.

Hesap, oturum, proje yetkisi, Save/history/export ve Publish App backend'ine aittir. Tasarım genel contract ve bindings ile bağlanır; engine hesapları bilmez. Yalnız bu backend kurucunun açıkça onayladığı auth kütüphanelerini kullanabilir. Genel `desen-store`, ayrı registry, bağımsız CLI ve isteğe bağlı npm sınırları korunur.

Tek Git deposu vardır; bağımsız repo çıkarma veya lisans seçimi bu kararla yapılmaz. `desen/playground` kimliği ve uyumluluk test adları ikinci ürün değildir. Port 8000, gerçek Save akışı ve açık insan kabulü kuralları değişmez. App'in güncel kullanımı ve kabulü [kendi kasasındadır](../../apps/desen-app/docs/README.md).
