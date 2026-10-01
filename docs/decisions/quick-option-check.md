# Hızlı seçenek denetimi

1 Ekim 2026 · Çalışma dalı. Kurucunun aynı gün yazdığı söz: "Son test de bitince tüm bulgularını önerilerini uygula … performansı bozulmamış MVP2'yi vermen." Önerilerden biri bu karardı. Dalın main'e girmesi ayrıca kurucunun denemesine ve açık onayına bağlıdır.

## Sorun

Codex dalında her ham seçim, "değer bununla tamamlanabilir mi" diye derinleşen bir tanık aramasından geçiyordu. Maliyet taslağın boyuyla üstel büyüyordu: 908 adımlık MVP 1 yeniden oynatması 75. adımda (Properties'in `state.derived` kaydı) durdu. Her uç durum yeni bir tanık, yeni bir checker bayrağı ve yeni bir karar dosyası getirdi. Normatif checker'a yalnız editörün kullandığı üç prob bayrağı girdi.

## Karar

- Bir seçenek hızlı bir denetimden geçer: seçim taslağa uygulanabilir mi; tamamlanan taslağı `finish_value` (yerel ve global geçerlilik) kabul ediyor mu; açık bir çağrıda imza yeni argument'ı, sonucu ve sabit gereksinimini kabul ediyor mu (çağrı artık argument alamıyorsa checker'ın tam hükmü); açık bir ad sorusunu sonlu örnek adlardan biri bitirebiliyor mu; bildirim listesinde yerleşmiş girdiler tek başına geçerli mi; sonraki adım için en az bir seçenek var mı.
- Bütün devamlar aranmaz. Bir seçim değeri tamamlanamaz bırakabilir (çıkmaz). Çıkmaz belgeyi etkilemez: taslak seçim durumundadır ve son adım atılarak geri alınır.
- Değer yalnız tamamlanınca ve `finish_value` bütününü denetleyince tek `Set` olarak yazılır. Yazılan her değer global geçerlidir; bu kural değişmedi.
- Normatif checker yalnız paylaşılan kuralları taşır (`call_parameters`, `editor_call_valid`, ortak kapsam yardımcıları). Editöre özel prob bayrakları, sonuç tekrar oynatma durumu, tanık araması ve 84 iç test silindi.

## Kaybedilen

"Sunulan her seçenek tamamlanabilir" garantisi (08 §8.6 madde 4'ün eski hâli). Yerine çıkmazlar sayılır: `crates/desen-core/tests/value_dead_ends.rs` on iki gerçek satırda rastgele yürüyüşlerle çıkmazı sayar ve bitirilen her değerin global geçerli olduğunu doğrular.

## Ölçüm

Ölçümler build log'daki aşama kaydındadır.

## Spec

08 §8.6 madde 4, madde 10 ("Sonraki argument") ve §8.6.1 madde 4; schema/00 §15.2 `text format F`; `<path>` serbest girişi §8.5 ve §8.6'da; performance.md.
