# Hızlı seçenek denetimi

1 Ekim 2026 · Çalışma dalı. Kurucunun aynı gün yazdığı söz: "Son test de bitince tüm bulgularını önerilerini uygula … performansı bozulmamış MVP2'yi vermen." Bu karar o önerilerden biri olarak sunuldu; çıkmazların tasarımcıya görünmesi kurucunun elle denemesinde (H0) onaylanana kadar öneridir. Dalın main'e girmesi ayrıca kurucunun açık onayına bağlıdır.

## Sorun

Codex dalında her ham seçim, "değer bununla tamamlanabilir mi" diye derinleşen bir tanık aramasından geçiyordu. Maliyet taslağın boyuyla üstel büyüyordu: 908 adımlık MVP 1 yeniden oynatması 75. adımda (Properties'in `state.derived` kaydı) durdu ve eski kapının tam test adımı 53 dakika sürdü. Her uç durum yeni bir tanık, yeni bir checker bayrağı ve yeni bir karar dosyası getirdi. Normatif checker'a yalnız editörün kullandığı üç prob bayrağı girdi.

## Karar

- Bir seçenek hızlı bir denetimden geçer: seçim taslağa uygulanabilir mi; tamamlanan taslağı `finish_value` (yerel ve global geçerlilik) kabul ediyor mu; seçimin tamamladığı her ifade tek başına hatasız mı (anahtarın kendi kuralı olan `structure.example`'da ifade denetimi yoktur: örnek adı bir sembol değil bir addır, satırı bütün değer denetimi yargılar); açık bir çağrıda imza yeni argument'ı, sonucu ve sabit gereksinimini kabul ediyor mu (çağrı artık argument alamıyorsa checker'ın tam hükmü); aritmetik, `<call>`, tekrar kaynağı, tür testi gibi biçimler beklenen type'a aykırı mı; açık bir ad sorusunu sonlu örnek adlardan biri bitirebiliyor mu; bildirim listesinde yerleşmiş girdiler tek başına geçerli mi; sonraki adım için en az bir seçenek var mı.
- Ad çakışması görünürlük sorusudur (D1001): yeni bir `let` adı yalnız o konumda görünen bir adla çakışırsa reddedilir; kardeş dalın aynı adı çakışma değildir. Noktalı bir ad (`geometry.position`) tek bir record key'idir (01 §7.13).
- Bütün devamlar aranmaz. Bir seçim değeri tamamlanamaz bırakabilir (çıkmaz): seçenek listesi boş kalır. Çıkmaz belgeyi etkilemez: taslak seçim durumundadır. Numaralı konsolda `b` ve deneme editöründeki `Back` düğmesi bir adım geri alır; `0` ve `Cancel` taslağı iptal eder.
- Değer yalnız tamamlanınca ve `finish_value` bütününü denetleyince tek `Set` olarak yazılır. Yazılan her değer global geçerlidir; bu kural değişmedi.
- Normatif checker yalnız paylaşılan kuralları taşır (`call_parameters`, `editor_call_valid`, `event_name_allowed`, ortak kapsam yardımcıları). Editöre özel prob bayrakları, sonuç tekrar oynatma durumu, tanık araması ve 84 iç test silindi.

## Kaybedilen

"Sunulan her seçenek tamamlanabilir" garantisi (08 §8.6 madde 4'ün eski hâli). Yerine çıkmazlar sayılır: `crates/desen-core/tests/value_dead_ends.rs` on iki gerçek satırda 100'er rastgele yürüyüşle çıkmazı sayar ve bitirilen her değerin global geçerli olduğunu doğrular. Ölçülen: 1200 yürüyüşün 167'si (yüzde 13,9) çıkmazda bitti, 547'si değer yazdı, 486'sı derinlik sınırını aştı. Çıkmazların 115'i bir member yolunda hiçbir yaprağı uymayan gruba inmekten, 10'u değeri tamamlamayan bir "bitir"den, 42'si tür olarak uyuşmayan operand ya da değer çiftlerinden çıktı. Rastgele yürüyüş amaçsız dolaşır; gerçek akışlarda çıkmaz oluşmadı: Tasks'ın 21 satırı ve MVP 1'in 905 adımı seçimle kuruldu. Açık iş: member yolu çıkmazını, gruba inmeden önce altında uyan bir yaprak olup olmadığına bakarak azaltmak.

## Ölçüm

Aynı konteynerde (4 çekirdek; kurucunun Mac'inden yavaş), release test ikilileriyle, `main`, Codex başı ve bu dal dönüşümlü 5 turda ölçüldü (medyan, ms):

| | main | Codex başı | bu dal |
|---|---|---|---|
| seçim geçişi (bütçe ≤ 16) | 21,8 | 13,6 | 13,4 |
| commit (≤ 50) | 112,7 | 96,3 | 88,8 |
| playground'ı yeniden açma (≤ 100) | 59,4 | 57,2 | 52,4 |

Mutlak sayılar Mac'te ayrıca ölçülür; burada yalnız aynı koşulda göreli karşılaştırma vardır. Bütçeler gevşetilmedi.

- 908 adımlık yeniden oynatma release'de geçti: test süresi 35 dk, 13 752 soru, 349 literal giriş, 446 ad, 0 kod girişi; soru başına ortalama 146 ms (büyüyen playground belgesinde, konteynerde). Küçük belgede ortalama 2,1 ms'dir (`value_dead_ends`, 15 275 soru).
- `cargo test --workspace` 7 dk sürdü; Codex başında aynı adım 53 dk sürüyordu. `cargo test -p desen-core --lib` 52 sn.
- Çıktı özgün playground'a eşittir; tek fark, editörün yazmadığı üç gereksiz `state.local` tipidir (08 §8.10 madde 3).

## Spec

08 §8.4 madde 3, §8.5, §8.6 madde 4, 6 ve 10, §8.6.1 madde 4; 05 §15.9; schema/00 §15.1, §15.2 (`text format F`) ve §15.5; `<path>` serbest girişi §8.5 ve §8.6'da; performance.md.
