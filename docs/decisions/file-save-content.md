# Üretilen dosyanın byte’larını genel file.save ile kaydetme

30 Eylül 2026 · Teknik karar.

`system.file.save` içeriği `text | file` kabul eder. Text UTF-8 olarak, file ise elindeki gerçek byte’larla mevcut shell isteğine taşınır. Dosya adı tasarımda zorunlu argument olarak verilir. `content` ve `url`’den yine tam olarak biri gerekir. Byte’ı olmayan file R7005’tir; boş içerik üretilmez.

Bu ihtiyaç package export’una özel değildir; tasarımın ürettiği veya seçtiği her dosya aynı request/handle/gesture yolundan kaydedilir. Web/macOS yeni bir wire biçimi veya editor backend’i almaz. Genel archive codec’iyle üretilen tam package böylece asset/vendor byte’larını kaybetmeden kaydedilebilir.

Norm değişen cümleler schema/05 `system.file.save` imzası ve content açıklaması ile R7005 tablosundaki byte’sız file nedenidir. 09 §5.3’ün `content: bytes?` shell isteği zaten bu byte sınırını tanımlar ve değişmez.
