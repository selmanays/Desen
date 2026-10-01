# Biçimli metin girişinin tamamlanabilirliği

**Sorun.** Bir çağrı özel bir metin biçimi beklediğinde boş metin tanığı geçerli sonuç vermeyebilir. Kurucu bu nedenle tasarımcının tamamlayabileceği bir seçeneği gizleyebilir.

**Karar.** Şemanın options facet'i genel `param: text format F` metadata'sı taşır. `iso-time` codec’ine ek olarak `expression-op`, gerçek `Node::Hole.op()` etiketini özel tanık olarak kullanır. `json`, `hex-color`, `email` ve `symbol-name` aynı genel metadata’yı kullanır; bir parametrede birden fazla facet alternatif codec tanıkları verir. JSON tanıkları gerçek serializer’dan gelir. Bu alternatifler tasarımcının girişini sınırlandırmaz; [ayrıntılı karar](parse-codec-witnesses.md). Gerçek evaluator'ın codec'i yalnız özel tamamlanabilirlik aramasında bir tanık verir; bu değer belgeye, seçim listesine veya kullanıcı girişine yazılmaz. Function adına göre özel durum yoktur. Tasarımcının metni değişmeden kalır; gerçek çağrı aynı checker ve evaluator'dan geçer.

**Spec değişikliği.** schema/00 §15.2 giriş notasyonuna biçim metadata'sı eklenir; schema/04 `logic.functions.time.time` ISO parametresini ve `logic.functions.document.expr` op parametresini bu facet ile açıklar. Dilin `text` type'ı, çağrı imzası ve geçersiz tarihin `none` sonucu değişmez.
