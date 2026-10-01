# Biçimli metin girişinin seçenek olarak sunulması

**Sorun.** Bir çağrı özel bir metin biçimi beklediğinde (ISO tarih, JSON, e-posta…) boş ya da rastgele bir örnek metin geçerli sonuç vermez. Hızlı seçenek denetimi bu yüzden tasarımcının yazabileceği `<text>` girişini gizleyebilirdi.

**Karar.** Şemanın options facet'i genel `param: text format F` metadata'sı taşır; `iso-time`, `expression-op`, `json`, `hex-color`, `email` ve `symbol-name` aynı yolu kullanır. Bir parametrede birden fazla facet alternatif biçimdir. Editör girişi sunarken bu biçimlerin gerçek evaluator codec'inden gelen örnek metinlerini dener. Örnek belgeye, seçim listesine veya kullanıcı girişine yazılmaz ve tasarımcının girişini sınırlamaz. Function adına göre özel durum yoktur; yazılan metin gerçek çağrı olarak aynı checker ve evaluator'dan geçer.

**Spec değişikliği.** schema/00 §15.2 giriş notasyonuna biçim metadata'sı eklenir; schema/04 `logic.functions.time.time` ISO parametresini ve `logic.functions.document.expr` op parametresini bu facet ile açıklar. Dilin `text` type'ı, çağrı imzası ve geçersiz tarihin `none` sonucu değişmez.
