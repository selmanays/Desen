# Build log

MVP'nin inşası sırasında yapılanların kısa kaydı. En yeni kayıt en üsttedir.

## 2026-09-27

**02:40 — 1. dalga başladı.** Yedi ajan ayrı git worktree'lerinde paralel çalışıyor:
- `syntax`: lexer, parser, belge modeli, note'lar, canonical printer, NFC.
- `schema`: `data.schema`'nın bütün entry'leri ve lint.
- `base`: deterministik math, SHA-256, JSON, SplitMix64, `DSNPKG1` archive.
- `unicode`: UAX #29 (grapheme, kelime), UAX #14 (satır kırma).
- `text`: TrueType ve variable font okuma, outline'lar, shaping, kerning.
- `render`: CPU renderer.
- `shell`: web shell'in platform katmanı, JS katmanı, `desen serve`.

**02:35 — M0 tamam.** Cargo workspace (Rust 1.90.0, 2024 edition), crate iskeleti, `desen-frame` sınır tipleri (09 §3–§6), spec'ten üretilen `data.schema` sırası ve diagnostic registry'si (10 §6). `scripts/check.sh` yerel kapıdır: generator kontrolleri, fmt, clippy, testler ve wasm build'i.

**02:20 — Doküman düzeltmeleri başladı.** Sample ve playground incelemesinin bulduğu çelişkiler üç kümede düzeltiliyor (editor komutları, dil anlamı, MVP ve engine sınırı), ardından bütün dokümanlarda çelişki taraması yapılıyor.

## Açık kararlar (sabah onayın gereken)

- **Font'lar.** İnternetten indirmeden, diskteki açık lisanslı dosyalar kullanıldı. `sans` için Google Sans variable font'ları seçildi (SIL OFL 1.1): ağırlıklar 400–700, düz ve italic. `mono` için Liberation Mono 1.04 kullanıldı; lisansı Liberation 1.x lisansıdır ve 700 ağırlığı yoktur. Tam OFL metni ve daha iyi bir mono font için indirme onayı gerekiyor.
- **Unicode verisi.** Spec Unicode 16.0.0'ı sabitliyor. Resmî UCD dosyaları diskte yok, bu yüzden veriler şöyle toplandı:
  - Normalizasyon: Python 3.14'ün `unicodedata`'sı. Bu doğrudan 16.0.0'dır.
  - Grapheme ve kelime sınırları: macOS ICU'sundan alındı ve Node 24'ün ICU 77'siyle (Unicode 16.0) birebir karşılaştırılıyor.
  - Satır kırma (`Line_Break`): macOS ICU'sundan, 16.0'da atanmış karakterlerle sınırlı olarak alındı. Ancak macOS ICU'su Unicode 17.0'dır ve bu veri 16.0 karşılığıyla doğrulanamıyor.

  Resmî `LineBreak.txt` ve test dosyalarını indirme onayı gerekiyor. Generator ara dosyaları UCD biçiminde yazıyor, bu yüzden resmî dosyalar geldiğinde kod değişmez.
