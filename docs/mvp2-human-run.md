# MVP2 insan denemesi

1 Ekim 2026 · Hazırlık listesi. Hiçbir adım henüz kurucu tarafından kabul edilmedi.

Otomatik replay, bir tasarımcının bu arayüzü yardımsız kullanabildiğini kanıtlamaz. H0 ve H4'ün amacı bunu ölçmektir. Son toplu kapı ve canlı shell kontrolleri geçince bu listeyle deneme yapılır. MVP1'in mevcut `[X]` işaretleri bu listeden bağımsızdır.

## H0: Seçerek kurmanın anlaşılabilirliği

Numaralı konsol, `desen choose --package <klasör> --output <yeni-klasör>` ile çalışır. Kaynak package korunur; çıktı klasörü önceden mevcut olmamalıdır. Tasarımcı kaynak kodu yazmaz; seçenek numarası ve yalnız seçilmiş literal/ad girdisi kullanır.

- [ ] Seçeneklerle bir page, kök Thing ve child Thing oluştur.
- [ ] Bir sayısal property ve bir renk property’sini literal girişle ayarla.
- [ ] Bir açık/kapalı property ve kapalı enum property’sini seçeneklerle ayarla; yokluk ile açık değerin ayrımını anlat.
- [ ] Bir local state alanı ve onu okuyan metin davranışı kur.
- [ ] Bir handler ve state’i değiştiren action kur; ifade kaynak kodu girme.
- [ ] Tamamlanmamış taslağı iptal et; belge değişmemeli. Geçersiz literal de belgeyi değiştirmemeli.
- [ ] Kök Thing’e açık `structure.screen: true` yaz; ayrı `set-entry` komutuyla başlangıç ekranını seç. Çıktıyı kaydet, yeniden aç ve gerçek runtime’da davranışını dene.

Seçenek listesi boş kalan taslak bir çıkmazdır ([karar](decisions/quick-option-check.md)); `0` ile iptal et ve nerede olduğunu kaydet. Her adım için süre, yardım ihtiyacı, çıkmazlar ve anlaşılmayan etiketler kaydedilir. Bekleme yüzünden bırakılamayan bir seçenek, yanlışlıkla çalışan bir değer veya source koduna ihtiyaç kabulü engeller.

## H4: Sıradan Desen arayüzünden tasarım

Güncel aday derleme web’de yalnız `127.0.0.1:8000` üzerinde `sh scripts/trial.sh editor` ile açılır. Native karşılığı `cargo run --release -p desen-shell-macos -- --package trials/editor.desen` komutudur. Bu bir deneme package’ıdır; mevcut playground projesinin kimliğini kullanmaz.

- [ ] `Literal or name` alanına yeni bir package kimliği gir; `New project` ile boş projeyi oluştur.
- [ ] Seçeneklerle page, bağımsız template ve birden fazla kök Thing kur; kavramlar birbirine dönüşmemeli.
- [ ] Property ve davranışları aynı seçenek modeliyle kur. Sadece metin, sayı, renk, yol ve ad girişlerinde serbest metin kullan.
- [ ] Tamamlanmamış değer belgeye yazılmamalı; `Cancel` belgeyi korumalı, `Back` taslağı bir adım geri almalı. `Apply value` yalnız tamamlanan değeri yazmalı.
- [ ] Bir template instance’ı kur; görünüm ve davranış parametrelerini açık değerlerle değiştir.
- [ ] Çalıştırılacak kök Thing’e açık `structure.screen: true` yaz; ayrı `set-entry` komutuyla başlangıç ekranını seç.
- [ ] `Save archive`, iptal, tekrar `Open archive` ve başka isimle kaydetmeyi hem web hem macOS'ta dene; gerçek başarılı dosya sonucu beklenmeli.
- [ ] Kaydedilen tasarımı `sh scripts/trial.sh designed <arşiv>` ile çalıştır; arşiv byte’ları değiştirilmemeli.
- [ ] Yardımsız kurulum için eksik kontrol, anlaşılmayan property grubu ve gereksiz adım sayısını kaydet.

### Tasks ve backend kabulü

Boş proje yukarıdaki genel düzenleme denemesidir. Backend kabulünde contract hazır verilir ([MVP2 brief’i](mvp-2.md#deneme-uygulaması-tasks)); `New project` bunu üretmez. `trials/tasks/seed.desen` yalnız mevcut Tasks manifest ve contract'ını taşır; page, Thing veya davranış satırı içermez. `cargo run --release -p desen-cli --example archive -- trials/tasks/seed.desen > .work/tasks-seed.dsnpkg` ile hazırlanıp `Open archive` ile açılır.

- [ ] Bu başlangıçtan Tasks brief'indeki liste/form, yüklenme/boş/hata/hazır durumları, boş başlık doğrulaması, pending kilidi ve duplicate mesajını yardım almadan kur. Kök ekranı ve entry’yi ayrıca belirle.
- [ ] Kaydettiğin arşivi `sh scripts/trial.sh designed <arşiv> --bindings trials/tasks/bindings.json` ile çalıştır.
- [ ] Aynı arşivi `sh scripts/trial.sh designed <arşiv> --bindings trials/tasks/bindings-alt.json --alt` ile çalıştır; tasarım byte'ları aynı kalmalı.

Editör ve bu iki çalışma arasında önceki `:8000` süreci kapatılır; yeni script’in yazdığı URL açılır. Aynı anda ikinci listener başlatılmaz. Sonuçta aynı tasarımın yalnız binding değiştirilerek iki API biçimiyle çalışması beklenir.

## Sonuç

H0: bekliyor. H4: bekliyor. Kurucunun açık kabulü olmadan bu işaretler doldurulmaz. Teknik kapı, otomatik replay ve canlı ajan denemeleri kendi kanıtlarıyla build log’da tutulur.
