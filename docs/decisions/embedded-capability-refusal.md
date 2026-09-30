# Uygulanmamış embedded package davranışını açıkça reddetme

`structure.package` henüz sub-engine çalıştırmaz. Kaynak ve configuration satırları ile invoked/requested handler’ları (capture/listen dahil) mevcut R7403 kapısından reddedilir; sessiz başarı yoktur. Aynı adları taşıyan ordinary record verisi etkilenmez. Example verisi load sırasında çalıştırılmaz; canvas için düzenlenebilir belge korunur. Runtime spread, 03 §9 gereği `structure.*` girişlerini mevcut R7015 ile dışlar; bu yapısal sınır ikinci kez uygulanmaz.

Bu karar property kaldırmaz ve bir Run preview’u eklemez. Tasarımcı arşivi normal shell’de açıkça çalıştırılır. Normatif dil zaten 09 §7.3 madde 5 ile her uygulanmamış kullanımı reddeder; değişiklik yalnız uygulanmış kapsamı mvp-subset’te eşitler.
