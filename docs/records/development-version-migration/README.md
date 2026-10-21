---
type: record
status: historical
scope: core
---

# 21 Ekim geliştirme sürümü dönüşümü

Kurucunun ayrıca istediği geçmiş sürüm dönüşümünün eşleme ve hash kayıtları burada Git ile korunur. Böylece temiz klonda hangi eski ürün kimliğinin hangi geliştirme kimliğine taşındığı bulunabilir. Bu kayıt sonraki agentlara yeniden göç yapma izni vermez.

- [Katalog](catalog.json): 15 belgenin özgün hash'leri, dönüşüm adımları ve tarihli doğrulama özeti.
- [Son eşleme envanteri](current.json): yedi paket kimliği, 24 eski → yeni yayın eşlemesi.
- [Belge dönüşümünde kullanılan ilk alt küme](applied_subset.json): beş kimliğin o adımda kullanılan, farklı hash taşıyan girdisi. Sonradan genişletilen envanterle aynı girdiymiş gibi gösterilmez.

JSON kataloğundaki `mapping_inputs.*.snapshot` yolları bu klasöre göredir. Diğer `local_path`, `original`, `mapping_snapshot` ve kanıt yolları göç sırasındaki repo köküne göre yerel arşiv konumlarıdır; temiz klonda bulunmaları beklenmez. Katalogdaki belge hash'leri yakalandıkları tarihli durumu tanımlar; belgelerin sonraki düzenlemeleri veya yeni kodun test sonucu değildir.

Tam özgün baytlar, özel hesap/proje revision ilişkileri ve geri dönüş yedekleri kaynak deposuna alınmaz; sahiplerinin Git dışı kanıt ve recovery alanlarında korunur. Bu küçük provenans indeksi o yedeklerin yerine geçmez. Güncel kural [sürümleme standardıdır](../../versioning.md).
