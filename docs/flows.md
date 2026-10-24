---
type: plan
status: planned
scope: core
---

# Desen Flows

Son güncelleme: 2026-10-24

Bu belge Desen'in hedef uçtan uca akışını anlatır; örnek uygulama Store'dur. GitHub bağlantısı, otomatik binding PR'ları, geliştirici contract'ını App'e getirme ve kodsuz tam davranış kurma henüz uygulanmış değildir. Bugünkü CLI yolu [geliştirici rehberinde](../apps/desen-docs/content/workflow.md), destek sınırı [kapsamda](engine-scope.md), ilkeler [kararlardadır](decisions.md).

## Bugünkü destek

| Parça | Durum |
| --- | --- |
| Gerçek Save/Publish, normal pull, bindings ve build kaydı | Uygulandı; App ve CLI testleri ayrı doğrular |
| Build'in binding/engine/platform bilgisine uyan yayının shell açılışında sorgulanması, doğrulama ve son iyi kaynak | Ortak shell politikasında uygulandı; [platform kararı](decisions/native-shell-publication.md) kabul sınırını anlatır |
| GitHub bağlama ve uyumsuz tasarım için otomatik PR | Hedef; uygulanmadı |
| Reactive data, streaming ve bütün örneklerdeki davranışlar | Dil hedefi; [kapsam sınırları](engine-scope.md) geçerli |
| App'te canlı preview ve kodsuz bileşik davranış kurucu | App yol haritası; tamamlanmadı |
| IDE'de agent'la üretim | `desen api` ve `desen mcp` `--package` olmadan istemcinin verdiği dosyalarla çalışır, diske yazmaz; `--package` ile klasörü işin kapsamıyla açar ve değişiklik kümesini disk korumalı kaydeder ([sözleşme](authoring-api.md#paket-klasörü-ve-disk-korumalı-kayıt)). Ortak rehber, araç, MCP yaşam döngüsü ve bağlam mesajı framework'ün `desen-agent` crate'indedir ve `desen mcp` onları kullanır ([karar](decisions/shared-agent-pipeline.md)); App backend'inin ortak hatta bağlanması planlıdır ([agent.md](agent.md#bugün-ve-plan)). Yeni paket iskeleti ve diskteki değişikliği birleştirme açıktır ([kurucu soruları](founder-questions.md)) |

Aşağıdaki PR'lı şemalar hedefi gösterir. Uyumsuz yayında bugünkü sistem son uyumlu sürümü korur; kendiliğinden GitHub PR'ı oluşturmaz.

## Kimler var

- **Tasarımcı:** Desen App'de tasarlar ve yayınlar.
- **Desen:** Package'ları saklar, uyumluluğu kontrol eder, PR açar, app'lere tasarım verir.
- **Geliştirici:** Tasarımcının yayımladığı pakette sadece `bindings.json`'u düzenler. İsterse projeyi App olmadan kendi IDE'sinde bir agent'la başlatır (bkz. 8).
- **Ajan:** IDE'de ya da App'te aynı genel yazarlık hattıyla paketi değiştirir; App'in arayüzünü kullanmaz ([ortak hat](decisions/shared-agent-pipeline.md)).
- **App:** Son kullanıcının cihazında çalışır. İçinde Desen engine'i (core ve renderer) ile platform shell'i vardır.

## Temel kural

Bir tasarım sürümü bir app'te ancak iki koşulla çalışır:

1. Tasarımın istediği her data ve action, app'in `bindings.json`'unda karşılanmalı.
2. App'teki engine, tasarımın istediği engine sürümünü karşılamalı.

Desen yayın anında bu kurala bakarak PR gerekip gerekmediğine karar verir. App de her açılışta bu kurala uyan en son sürümü alır.

## Genel bakış

```
Tasarımcı ──yayınlar──▶ Desen ──kendine uyan en son tasarım──▶ App
                          │
                          └──▶ GitHub PR ──▶ Geliştirici
                               (sadece temel kural sağlanmıyorsa)
```

Her proje App'te başlamaz: geliştirici paketi kendi IDE'sinde bir agent'la da üretebilir (bkz. 8).

## 1. Tasarım ve ilk yayın

```
Tasarımcı    editor'de thing'lerle Store'u tasarlar
    │
Tasarımcı    dışarıdan gelecek şeyleri örnek içerikle kullanır:
    │          ürün listesi → products (data)
    │          "Log in" button'ı → login (action)
    │
Editor       bunları contract'a ekler
    │
Tasarımcı    status'leri tasarlar ve preview'da dener:
    │          products: loading, empty, error, ready
    │          login: pending, success, error
    │
Tasarımcı    yayınlar
    │
Desen        sürüm 1'i paketleyip saklar; henüz bir repoya bağlı değil
```

## 2. Repoya bağlama

```
Geliştirici  desen package'ıyla Store'u reposuna çeker
    │
Desen        repoya iki şey koyar:
    │          desen.package/    design package'ın kopyası, dokunulmaz
    │          bindings.json   sol tarafı dolu, sağ tarafı boş
    │
Geliştirici  repoyu GitHub'da Desen'e bağlar (PR açılabilsin diye)
    │
Geliştirici  bindings.json'un sağ tarafını doldurur:
    │          API adresi, her data ve action'ın endpoint'i, field eşlemeleri, auth
    │
Geliştirici  bağlantıları desen package'ıyla kontrol eder
    │          eksik ya da hatalı binding varsa görür
    │
Geliştirici  app'i kendi süreciyle yayına alır
```

App'in içinde Desen engine'i, platform shell'i, design package'ın kopyası ve `bindings.json` bulunur.

## 3. App çalışırken

Açılış:

```
App          açılır; kendi engine sürümünü ve bindings.json'unu bilir
    │
App          güncel kopyasıyla açılır (ilk açılışta ve cevap yoksa repodaki kopya)
    │          ve Desen'e kendine uyan en son sürümü sorar
    │
Desen        o sürümü söyler
    │          farklıysa app onu indirir ve bir sonraki açılışta çalıştırır
    │
Core         tasarımı hesaplar ve draw part'lara indirir
    │
Renderer     part'ları piksele çevirir
    │
Shell        pikselleri ekrana koyar
```

Etkileşim:

```
Kullanıcı    "Log in"e dokunur
    │
Shell        dokunmayı core'a iletir
    │
Core         logic'i çalıştırır: login(email, password)
    │          binding adapter bindings.json'a göre HTTP request'ini kurar:
    │          POST https://api.store.com/login
    │          button pending status'üne geçer
    │
Shell        request'i gönderir
    │
Shell        cevabı core'a iletir
    │
Core         status'ü günceller (success ya da error), ekran yeniden çizilir
```

Stream döndüren action'larda status pending → streaming → success, error ya da cancelled olur; bkz. [chat sample](samples/chat.md).

## 4. Güncelleme

```
Tasarımcı    değişiklik yapar ve yayınlar (sürüm 2)
    │
Desen        temel kurala bakar
    │
    ├─ kural sağlanıyor
    │    Desen        sürüm 2'yi yayına alır
    │    App          sürüm 2'yi bir sonraki açılışında indirir
    │                 ve ondan sonraki açılışta çalıştırır
    │    Geliştirici  hiçbir şey yapmaz
    │
    └─ kural sağlanmıyor
         Desen        sürüm 2'yi bekletir, app'ler sürüm 1'de kalır
         Desen        GitHub'da PR açar:
                        design package'ın yeni kopyası
                        bindings.json'a yeni satırlar, sağ tarafı boş
                        gerekiyorsa desen package'ının yeni sürümü
         Tasarımcı    editor'de "geliştirici bekleniyor" görür
         Geliştirici  sağ tarafı doldurur, PR'ı birleştirir, yayına alır
         App          yeni bindings.json'la yayına alınanlar sürüm 2'yi çalıştırır
                      eskiler sürüm 1'de kalır ve bozulmaz
```

Örnekler:

| Değişiklik | Sonuç |
|---|---|
| Button'ın rengi değişti | Otomatik yayın |
| Bir screen yeniden düzenlendi | Otomatik yayın |
| `products` artık kullanılmıyor | Otomatik yayın (fazladan binding zarar vermez) |
| Favorites listesi eklendi, `favorites` bindings.json'da yok | PR |
| Engine'in yeni bir capability'si kullanıldı | PR (`desen` package'ı güncellenmeli) |

## 5. Rollback

```
Tasarımcı    yayındaki sürümde bir hata fark eder
    │
Tasarımcı    editor'de önceki sürümü seçip yeniden yayınlar
    │
Desen        temel kurala bakar; önceki sürüm uyumluysa doğrudan yayına alır
    │
App          yeniden yayınlanan sürümü bir sonraki açılışında indirir
             ve ondan sonraki açılışta çalıştırır
```

## 6. Geliştirici önce başlarsa

```
Geliştirici  bindings.json'a kendi data'sını ekler, iki tarafı da doldurur:
    │          "orders": { "get": "/orders" }
    │
Desen        repodaki bindings.json'u okur
    │
Tasarımcı    editor'de orders'ı hazır binding olarak görür ve kullanır
    │
Tasarımcı    yayınlar
    │
Desen        orders zaten karşılanıyor; PR gerekmez, sürüm yayına girer
```

## 7. Editor'ün kendini güncellemesi

Editor de sıradan bir Desen app'idir: kendi design package'ı ve `bindings.json`'u vardır, binding'leri Desen'in Rust backend'ine bağlanır. Burada tasarımcı da geliştirici de biziz; editor'ün PR'ları Desen'in kendi reposunda açılır.

```
Biz          editor'de editor'ün kendi package'ını açarız
    │
Biz          değiştirir, preview'da deneriz; çalışan editor etkilenmez
    │
Biz          yayınlarız
    │
Desen        temel kurala bakar: sağlanıyorsa yayında, değilse PR
    │
Editor       yeni sürümü bir sonraki açılışında indirir
    │          ve ondan sonraki açılışta onunla açılır
    │
Editor       yeni sürüm açılamazsa öncekiyle açılır, hata oradan geri alınır
```

## 8. IDE'de başlayan proje

```
Geliştirici  Desen CLI'yi kurar; App gerekmez
    │
Geliştirici  IDE'sindeki agent'ı desen mcp --package'a ya da desen api --package'a bağlar
    │
Host         yerel desen.package/'ı işin kapsamıyla genel yazarlık oturumunda açar
    │
Ajan         projenin token, template, type ve contract'larını okur
    │          typed komutları preview, check ve apply ile uygular
    │          desen_save ile doğrulanmış değişiklik kümesini klasöre kaydeder
    │
Geliştirici  desen check ve desen run ile dener
    │          backend'i bindings.json ile bağlar
    │
Geliştirici  isterse projeyi Open project ile App'e alır
                 düzenlenebilir kaynak App storage'ı olur
                 repo sonraki yayınları desen pull ile alır
```

`--package` olmadan oturum dosyaları istemciden alır ve kaydı istemci yapar; `--package` ile host klasörü açar ve `desen_save` disk korumalı kaydeder ([yazarlık API'si](authoring-api.md#paket-klasörü-ve-disk-korumalı-kayıt)). Ortak rehber ve araç `desen mcp`'de çalışır; App'te canlı checkpoint'ler [ortak hat kararının](decisions/shared-agent-pipeline.md) planıdır.
