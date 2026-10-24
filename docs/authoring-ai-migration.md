---
type: plan
status: current
scope: core
work: open
---

# Yazarlık API’sinin yeni kaynak düzenine taşınması

22 Ekim 2026 kurucu isteğiyle eski çalışma seçici olarak codex/authoring-ai-new-architecture dalına taşındı. Temel commit 8fdf227b08845fc88ad4f8adc148901e2723d575; mimari main f9f5f813 bu dala 203930f8, son script/tools düzeni fc6a2629 ise 558d37b6 ile alındı. Eski dal topluca merge edilmedi. Yeni dal henüz main’e birleştirilmedi ve push yapılmadı.

Genel Session, kısmi typed builder, atomik/revision korumalı işlemler ve CLI API/MCP altyapıya aittir; [uygulanan sözleşme](authoring-api.md) tam dil kapsamından ayrılır. Framework/SDK/CLI 0.2.0 yerel teslimi hazırlandı. Dil, engine uyumluluğu ve API protokol numarası korunur. npm/dağıtım metadata’sı 0.2.0-dev.1 tabanına uyarlandı; public upload yapılmadı.

AI hesap girişi, model seçimi, sağlayıcı taşıması, lease, kota, HTTP ve sıradan Desen arayüzü [App kasasında](../apps/desen-app/docs/ai-design.md) izlenir. Ajan rehberi, araç tanımı, MCP yaşam döngüsü, doğrulanmış değişiklik kümesi ve çalışma bağlamı/kapsamı IDE ile ortak genel framework işidir; 23 Ekim [ortak agent hattı](decisions/shared-agent-pipeline.md) ve [token](decisions/design-tokens.md) kararları bu dalda aşamalı uygulanıyor, henüz tamamlanmadı; IDE'nin `--package` host'u (madde 3) klasörü işin kapsamıyla açar ve yalnız değişen dosyaları yazan [disk korumalı kaydı](authoring-api.md#paket-klasörü-ve-disk-korumalı-kayıt) sunar. App kendi workspace/kilidini, testlerini ve target alanını kullanır. Onaylı SDK arşivi App’e kuruldu ve pin doğrulandı; kurulu SDK düzenlenmedi. App’in üçüncü taraf auth bağımlılıkları altyapıya eklenmedi. Mevcut native indirme, ZIP, adoption ve yayın hedefleri korunur.

## Doğrulananlar

- Tam framework kapısı check: ok; genel mimari ölçümleri ve gerçek macOS pencere/yeniden açma smoke testi geçti. Yeni testlerin temel commit karşılığı [ayrı test makbuzunda](authoring-api-tests.md) sınırlarıyla açıklanır: yedi gerçek assertion hatası ile eksik API derleme kanıtı aynı şey sayılmaz.
- App tasarımı gerçek hesap projesinde Save → Publish → normal pull ile 0.2.0 olarak tüketildi; designer history elle değiştirilmedi. App’in kendi tam kapısı 347 Rust testiyle check: ok verdi; gerçek sağlayıcı kabulü App kasasında ayrı izlenir.
- Güncel main sonrası monorepo bakım kapısı maintenance: ok. Kaynak sahipliği, vault metadata/bağlantı/haritaları ve ortak araç testleri geçti.
- Eski kaynak, pending merge index/yamaları, tasarım tarihçesi ve seçili test programları SHA-256 envanteriyle korundu. Repo dışındaki DesenBackups/authoring-ai-old-donor-20261022T102954Z snapshot’ı bağımsız verify ile doğrulandı. Bu aynı SSD üzerindeki kopyadır; disk kaybına karşı dış cihaz yedeği değildir.
- Koruma ve açık dosya denetiminden sonra eski codex/architecture-api-plan dalı ve worktree Git üzerinden kaldırıldı. Uzak dalın bulunmadığı salt okunur sorguyla doğrulandı. App’in kuyruğa aldığı archive işlemi tamamlanmış sayılmadı; kurtarma kaynağı Git bundle, yamalar ve doğrulanmış snapshot’tır. Kalıcı hesap verisi ve sırlar taşınmadı.

## Açık kabul

App’in tam kapısı ve normal ürün runtime geçişi geçti; aynı 8000’de 46 public HTTP kontrolü doğrulandı. Gerçek ChatGPT/Claude denemesi yeniden başlayan sunucuda normal Desen oturumunun yenilenmesini bekler; güncel kabul [App AI notundadır](../apps/desen-app/docs/ai-design.md). Tam typed builder, Cursor üzerinde gerçek kullanım ve iki modelle gerçek veri pilotu özgün [onaylı planın](architecture-api-plan.md) kalan hedefleridir; taşımanın tamamlanması bunların kabulü değildir. Agent testleri insan kabulü yerine geçmez.

Kanıtlar [artifacts/authoring-ai-migration](../artifacts/authoring-ai-migration/) altındadır. Bu yerel çalışma public deploy veya npm yayını değildir.
