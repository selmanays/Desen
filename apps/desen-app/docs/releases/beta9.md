---
type: record
status: historical
scope: desen-app
---

# Geliştirme teslimi 0.1.0-dev.9 — tarihsel makbuz

Bu tarihsel makbuz yalnız aşağıdaki tarih ve kaynak sürümünü doğrular; bugünkü etkin sürüm, kapsam veya insan kabulü değildir. Güncel işlemler [operasyon rehberinde](../deployment.md), kabul [insan koşusundadır](../human-run.md).

**21 Ekim sürüm kimliği dönüşümü.** Bu kayıttaki Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Dönüşüm kaydı ve özgün belge hash’leri](../../../../artifacts/20261021-development-versioning/history-document-originals/catalog.json) eski kimlikleri korur.

11 Ekim 2026. Bağımsız dağıtımın katalog kimliği `0.1.0-dev.9`, ayrı dil/runtime uyumluluğu `1.0.0`; özgün canlı konum `/srv/desen/releases/live-20261010-beta9`. Dört servis etkindi; [aktivasyon kaydı](../../../../artifacts/legacy-target/live-beta9-activation.log).

## Arşivler ve temiz kurulum

| Hedef | Bayt | SHA-256 |
| --- | ---: | --- |
| Apple Silicon macOS | 7.975.445 | `6db24773d1df2485bd3a30d163869bed44307bd911631f32dde86cc1595e84de` |
| x64 GNU/Linux | 8.223.174 | `4b000995b7fc2d64c5ffd91e583d93cd5e3993d35be60eff4649689564016908` |

Arşivler kendi platformlarında hazırlandı. Aktivasyondan sonra iki yeni prefix'e gerçek HTTPS installer ile kuruldu; arşiv, mimari, manifestteki bütün dosyalar ve ortak WASM doğrulandı. WASM SHA-256: `052968a494619bfc025f679f37f58f030ae55446a933c58e35bac50005369508`.

Her iki platformda boş `PATH` ile App `0.0.3` ve Run `0.0.1` için `pull`, gerçek public bindings ile `check`, özel ortam değişkeniyle yetkilendirilmiş `register` ve kayıtlı sürümü yeniden `pull` geçti. Node/npm kullanılmadı. `desen/live-verification@0.0.1` çekildi ve kaynak kontrolü geçti; bağlantısı tanımlanmamış scaffold'a sunucu değeri uydurulmadı. [Mac makbuzu](../../../../artifacts/legacy-target/live-distribution-proof/mac-beta9-final/receipt.json), [Linux makbuzu](../../../../artifacts/legacy-target/live-distribution-proof/linux-beta9.json).

Linux'ta aynı kurulu CLI, boş `PATH` ile loopback 8000'de `run` çalıştırdı. HTML/JS/WASM, DSNPKG ve bindings HTTP 200; statik dosyalar kurulu baytlarla eşit. Yabancı Host 403, ham kaynak yolu 404. Yalnız testin child süreci kapatıldı. Mac'te ayrı `run` başlatılmadı; mevcut yerel launcher korundu.

Temiz kurulumlar ve tam kapı sonrasında installer'daki iki gereksiz AWK regex kaçışı kaldırıldı. Aynı sabit manifest Mac/GNU awk'ta eşit çıktı verdi, uyarı kalmadı; mevcut 13 dağıtım testi geçti. Canlı HTTPS installer kaynakla birebir eşit: SHA-256 `889e52619234bdd6a2b8a730ec5ab3d194351455df95c9044241d9d75a10470d`. [Ayrı makbuz](../../../../artifacts/legacy-target/live-distribution-proof/installer-portability/receipt.json). İlk kurulum makbuzları eski installer hash'ıyla korundu; arşiv/runtime değişmedi, yeniden kurulum veya tam kapı tekrarlanmadı.

## Gerçek App kanıtı

App gerçek Save now/Publish ile baş 317'den `desen/playground@0.0.3`, Run baş 6'dan `desen/run-site@0.0.1` yayımlandı. Kaynak ve geçmiş elle değiştirilmedi. Canlı ilk hesap, Entry ekledikten sonra baş 9'u `desen/live-verification@0.0.1` yayımladı; sonraki autosave baş 10 oldu.

Aktivasyon sonrası son native shell ilk giriş denemesinde geçti; gerçek HTTPS bindings ile baş 10'u açtı. Export → Download ZIP → NSSavePanel varsayılan `desen-live-verification.zip` adıyla, ad düzenlenmeden kaydetti. [Makbuz](../../../../artifacts/legacy-target/live-deployment-proof/native-final-zip.json), [ekran](../../../../artifacts/legacy-target/live-deployment-proof/native-final-save-name.jpg), [ZIP](../../../../artifacts/legacy-target/live-deployment-proof/desen-live-verification.zip): 8.260 bayt, CRC geçti; SHA-256 `47cab3f31aec38beb5b9679fa4faf4d52b4d4715fd452fed5f0b8717b7f9efbc`.

Web'de yeni giriş, baş 10'u açma, sayfayı `verification` olarak adlandırma ve otomatik kayıt geçti. Browser reload sonrası baş 11 yeniden açıldı; `Page verification` ve `Saved to your account` görüldü. [Ekran](../../../../artifacts/legacy-target/live-deployment-proof/web-final-reopened.jpg). Yayımlanmış `0.0.1` kaynağı değişmedi.

Önceki native giriş denemesi nginx'e ulaşmadan 30 saniyede ağ hatası vermişti; aynı binary ile tekrar ve genel HttpClient GET/POST denetimi geçti. İlk geçici hatanın nedeni tanılanmadı. IAB için gerçek ZIP indirme makbuzu yok; ZIP kanıtı native kayda aittir.

## Kontroller ve sınırlar

- [Tam kapı](../../../../artifacts/legacy-target/live-final-gate-7.log) `check: ok`: üç release UI rebuild geçti; 1.520,96 saniye, B2 47.237 ve B1 940 eşit tick. Workspace kontrolleri son ZIP adı düzeltmesinden önceki backend'i sınadı. Ardından dar düzeltmenin eski uygulamada [FAIL](../../../../artifacts/legacy-target/live-export-filename-proof/base.log), güncelde [18 App + 2 HTTP unit testi PASS](../../../../artifacts/legacy-target/live-export-filename-proof/current.log), gerçek [App Web export PASS](../../../../artifacts/legacy-target/live-export-filename-proof/app-web-current.log), [strict clippy PASS](../../../../artifacts/legacy-target/live-export-filename-proof/clippy.log) ve bağımsız inceleme kanıtları alındı.
- Yayın kararı ve kalıcı kayıt ortak kimlik kilidinde tutulur. Ayrı Registry regression'ı eski uygulamada FAIL, güncelde PASS; Registry 21, Store 21, App 18 ve 2 HTTP unit testi geçti. Son App backend SHA-256 `90a8768f264f5522deee280b28c5d927bb2ad24e138437df9e3eba5a2b4bc5bf`; Registry `63d48dd958eef105e0919779f2f341ee4a8e3456ba39285cb02cdd9a8f25b8bd`.
- Gerçek HTTPS'te oturumsuz current-user 200/null, özel projeler 401, yabancı Origin 403. İki hesap arasındaki proje/yayın izolasyonu backend testlerinde ölçüldü; canlı UI kanıtı tek hesaba aittir.
- `initial` ve 0.1.0-dev.8 Linux arşivi korunur. Özel hesap/projeler `/srv/desen/private/app/` altında release'den bağımsızdır; geri dönüş geçmişi geri sarmaz.
- Public npm `0.1.0-dev.7` eski runtime'ı taşır. Yeni Markdown, secure-entry maskesi ve reactive clock bağımsız 0.1.0-dev.9 kanalındadır. 0.1.0-dev.9 adapter/SDK kaynakta hazır; npm yüklemesi, push veya merge yapılmadı.
