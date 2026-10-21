---
type: guide
status: current
scope: core
---

# Geliştirme sürümleme standardı

Desen ve referans uygulamalar henüz resmî ürün dağıtımına çıkmadı. Kurucu ilgili ürün için açıkça istemedikçe Desen'e ait bütün etkin ürün sürümleri `0.` ile başlar; `1.0.0`, `1.0.0-dev` veya daha büyük bir major sürüm verilmez. Bu kural altyapı, CLI/SDK/npm paketi, servis ve bağımsız referans uygulamaları kapsar.

[SemVer 2.0.0](https://semver.org/spec/v2.0.0.html#spec-item-4) major `0`'ı ilk geliştirme dönemi olarak tanımlar. Aşağıdaki artış ve kurucu onayı kuralları Desen'in bu dönem için seçtiği politikadır.

## Numara nasıl seçilir?

| Durum | Kural |
| --- | --- |
| İlk geliştirme yayını | `0.1.0`; henüz yayımlanmamış taslak `0.0.0` kalabilir |
| Mevcut geliştirme hattında düzeltme | `PATCH` artar: `0.2.3` → `0.2.4` |
| Yeni yetenek veya uyumsuz değişiklik | `MINOR` artar, `PATCH` sıfırlanır: `0.2.4` → `0.3.0`; uyumsuzluk ilgili ürün belgesinde açıklanır |
| Yalnız agent çalışması, commit, Save veya test | Kendiliğinden sürüm artırılmaz; kaynak kimliği/revision kanıt için kullanılır |
| İlk resmî ürün sürümü | Kurucunun o ürün için açık isteği olmadan major `0` değişmez |

Ürünler bağımsızdır; aynı sürümü taşımaları gerekmez. Bir ürünün paket, manifest, launcher ve dağıtım metadatası aynı teslimi anlatıyorsa kendi içinde tutarlı tutulur. `0.MINOR.PATCH` geliştirme kimliğidir; sonuna `dev` eklemek şart değildir. Dağıtım hattı ayrı ön sürüm kimliği gerektirirse `0.1.0-dev.17` gibi `dev.N` kullanılabilir; bunun major'ü de `0` kalır. Mevcut yayımlanmış paket sürümü başka içerikle üzerine yazılmaz.

## Hangi sayılar değişmez?

- `cargo build --release` ve `target/release/` optimize derleme profilidir; resmî ürün yayını sayılmaz ve yeniden adlandırılmaz.
- Dil, schema, protokol, veri biçimi, API revision ve test fixture sürümleri ürünün dağıtım sürümünden ayrıdır. Örneğin `language 1` veya semver davranışını sınayan `1.2.3` verisi bu kuralı ihlal etmez.
- `desen --version` CLI ürün sürümünü, `desen --engine-version` ayrı dil/runtime uyumluluğunu gösterir; `engine: "1.0"` resmî ürün `1.0.0` çıkışı değildir.
- Üçüncü taraf bağımlılıklarının gerçek sürümleri değiştirilmez. Sabitlenmiş SDK arşivi kendi kaynak kimliğini korur; kurulu kopyası yerinde düzenlenmez.
- Tasarım yol haritasındaki “version 1/2” belge adları ürünün `1.0.0` dağıtımı değildir. Normal geliştirme tarihli log, geçmiş revision, değişmez yayın ve kanıt kimliklerini yeniden numaralamaz. Kurucunun ayrıca istediği toplu tarihçe göçü aşağıdaki ayrı sözleşmeye tabidir.

## Açık operatör göçü

Kurucu 21 Ekim'de geçmiş Desen ürün sürümü kayıtlarının da `0.x` geliştirme düzenine alınmasını ayrıca istedi. Bu, agentların sonraki işlerde kendiliğinden tarihçe değiştirme izni değildir. Göç önce özgün dosyaları ve SHA-256 kimliklerini, veri sahibinin tutarlı yedeğini ve geri dönüş yolunu korur. Eski → yeni sürüm tablosu ile değişen source/archive/object/revision hash bağlantıları birlikte kaydedilir; göç tamamlanmadan yeni katalog etkin sayılmaz. Geçmiş el yordamıyla üretilmez veya yamalanmaz; açık kapsamlı operatör aracı ilişki ve içerik bütünlüğünü doğrular.

İnsanların okuduğu tarihli belgeler yeni geliştirme kimliğini kullanabilir; her biri özgün hash'li kayda bağlanan dönüşüm notunu taşır. Eski numaralar yalnız bu provenans/yedek kataloglarında kalır. Ham test logları, checksum'lar ve önceki sonuç makbuzları yerinde yeniden yazılmaz: onlar özgün baytları doğrular, yeniden adlandırılmış yeni paketi test etmiş sayılmaz. Yeni kaynak için ayrı doğrulama makbuzu gerekir. Dağıtımın eski ön sürüm etiketleri `0.1.0-dev.N` gelişim kimliğine, uygulama yayınları kendi kronolojik kataloglarına eşlenir; sayısal benzerlikten uygulama eşlemesi uydurulmaz.

Bu aşamanın [kalıcı provenans kaydı](records/development-version-migration/README.md) Git içinde eski → yeni sürüm tablosunu, kullanılan iki ayrı eşleme girdisini ve özgün belge hash'lerini korur. Ham özgün dosyalar ve özel veri yedekleri sahibinin Git dışı kanıt alanında kalır; kaynak kataloğu bu yedeklerin yerine geçmez. Dil/protokol/schema ve üçüncü taraf sürümleri göç kapsamına girmez.

## Agent çalışma kuralı

Her agent etkin ürün sürümü eklemeden veya değiştirmeden önce bu kurala uyar; gerekçesiz otomatik bump yapmaz. Tüketici reposunun `AGENTS.md` dosyası temel kuralı üst checkout gerektirmeden taşır. Güncel komut, manifest ve dağıtım metadata'sı değişiklikle birlikte kontrol edilir. Açık operatör göçü dışında tarihçeye toplu sayı değiştirme uygulanmaz.

Her kaynak sahibinin kökünde `python3 -B scripts/check-versions.py` yerel `version-policy.json` dosyasını denetler; aynı kontrol sahibinin normal kapısına dahildir. Framework denetimi uygulamaları gerektirmez; portföy düzeyindeki bakım kapısı ayrı sahipleri ayrıca doğrular. Dosya politikası veya denetimi gevşeterek major yükseltme yapılamaz.

Yerel registry'ye Publish, test paketi üretmek veya optimize binary derlemek resmî çıkış değildir. Public dağıtım, npm yükleme ve Git push için mevcut ayrı yetki kuralları geçerlidir. İleride major yükseltme açıkça istendiğinde ilgili ürünün sürümleme kuralı ve otomatik denetimi aynı değişiklikte güncellenir; bütün ürünlerin izni var sayılmaz.

Bu standardın çıkış kararı [kurucu kaydındadır](founder-questions.md#2026-10-21--resmî-dağıtım-öncesi-bütün-ürünler-0-sürümünde-kalacak).
