---
type: plan
status: current
scope: core
---

# Yazarlık API’sinin yeni kaynak düzenine taşınması

22 Ekim 2026 kurucu isteğiyle eski çalışma dalı yeni bağımsız kaynak düzenine seçici olarak taşınıyor. Temel commit 8fdf227b08845fc88ad4f8adc148901e2723d575, yeni dal codex/authoring-ai-new-architecture. Eski dalın toplu merge’i kullanılmaz.

Genel Session, typed builder, atomik/revision korumalı işlemler ve CLI API/MCP Desen altyapısına aittir; [uygulanan sözleşme](authoring-api.md) tam dil kapsamından ayrılır. Yeni yeteneği App’e immutable kaynak SDK olarak teslim etmek için framework/SDK/CLI 0.2.0 hazırlanır. Dil, engine uyumluluğu ve API protokol numarası değişmez. npm ve önceki dağıtım kanıtları bu yerel SDK teslimiyle yeniden yayımlanmış sayılmaz.

AI auth, hesap/model seçimi, işler ve sıradan Desen arayüzü [App kasasında](../apps/desen-app/docs/ai-design.md) izlenir. App kendi Cargo workspace/kilidini, testlerini ve target alanını kullanır. SDK yerinde düzenlenmez; yeni arşiv/pin ve App kapısı ayrı doğrulanır. App bağımlılıkları altyapıya sızmaz. Mevcut native indirme, ZIP, adoption ve yayın hedefleri korunur.

## Sıra ve kabul

1. Genel API’yi ve bağımsız regresyonları taşı; framework kapısını çalıştır.
2. Kaynak SDK arşivini hash/envanter ile sabitle; App’in kendi pin/kilidini yenile.
3. App backend ve UI testlerini kendi kapısında çalıştır. Tasarım önerisini gerçek hesap projesi → Save → Publish → normal pull ile tüket. Designer history elle değiştirilmez.
4. Eski kaynak, pending merge yamaları, tasarım tarihçesi ve seçili test kanıtlarını SHA-256 manifestiyle artifacts alanında koru. Doğrulama ve koruma tamamlandıktan sonra eski dal/worktree kaldırılır. Kalıcı hesap verisi ve sırlar taşınmaz.

Yeni testlerin temel commit karşısındaki başarısızlıkları ve yeni kaynak sonuçları ayrı kaydedilir. Eski dalın başarılı kapısı yeni mimari kabulü değildir. Native/insan kabulü, gerçek ChatGPT/Claude ile başarılı tasarım, tam typed builder ve iki modelle gerçek veri pilotu tamamlanmış sayılmaz; özgün onaylı hedefler korunur.

Kanıtlar [artifacts/authoring-ai-migration](../artifacts/authoring-ai-migration/) altındadır. Sonuçlar tamamlandıkça aynı not güncellenir. Bu aşama Git push, public deploy veya npm yayını değildir.
