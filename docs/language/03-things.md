# Things, templates and instances

Bu bölüm bir tasarımın yapısını anlatır: thing'ler ve rolleri, template'ler (`structure.template`) ve instance'lar (`structure.instance`), parameter'lar, argument'lar ve `bind`, template ile instance arasındaki handler birleşimi, `structure.example`, slot'lar, `structure.each`, `structure.spread`, recursion, property önceliği, screen'ler, entry ve route'lar. Satırların sözdizimi [01](01-syntax.md)'de, dosya yerleşimi [02](02-package.md)'de, declaration entry biçimleri [04](04-state-data-contract.md)'te, `data.schema` satırları [schema/](schema/00-model.md) altındadır. Kodların metni [10](10-diagnostics.md)'dadır.

## 1. Thing

### 1.1 Tanım

1. Thing, Desen'in tek node'udur. Bir adı, argument'ları, property'leri, child'ları ve notu vardır. Belgedeki biçimi [08](08-document-editor.md)'dedir.
2. Bir thing'in gövdesinde sadece üç tür satır olur: argument satırı, property satırı ve child `thing` satırı ([01](01-syntax.md)).
3. Bir thing'in türü ayrıca saklanmaz. Property'lerinden çıkar (§1.3). Page, thing'lerin çalışma alanıdır; onların türünü veya kapsamını belirlemez.
4. Gövdesi boş bir thing geçerlidir: `thing spacer`.

### 1.2 Ad

1. `thing NAME` satırındaki ad, thing'in `identity.name`'idir. Statiktir; `@name` onunla çözülür ([05](05-expressions-types-functions.md)) ve thing'in identity'sinin parçasıdır ([08](08-document-editor.md)).
2. Bir thing'in child'larının adları birbirinden farklıdır. Aynı adı taşıyan iki kardeş D1008'dir. Bir instance'ın fill thing'leri de onun child'larıdır, bu kurala girerler.
3. Bir page'in üst düzey thing'lerinin adları o page içinde tektir ve page adından bağımsızdır. Screen ve template adları ayrıca package genelinde ortak namespace'te tektir ([02](02-package.md)).
4. Ad bir tanımlayıcıdır. İnsanın okuyacağı etiket `identity.metadata`'nın `label` anahtarıdır ([schema/01](schema/01-geometry-layout.md) I3).

### 1.3 Roller

Bir thing'in rolü property'lerinden ve yerinden çıkar:

| Rol | Nasıl olur | Nerede olabilir |
|---|---|---|
| screen | `structure.screen: true` | page'in üst düzey thing'i (§12) |
| template | `structure.template: true` | `templates/<name>.dsn` dosyasının root'u (D3013) |
| instance | `structure.instance: T` | screen ya da template olarak işaretlenmemiş her thing; sıradan üst düzey thing dahil (D3014) |
| placeholder | `structure.slot: N` | bir template tanımında, instance root olmayan bir thing (§7.2) |
| fill thing | bir instance'ın gövdesine doğrudan yazılmış child | instance'ların child'ları (§7.3) |
| sıradan thing | yukarıdakilerin hiçbiri | her yer |

Screen ve template birbirini dışlar; child thing bu iki rolü taşıyamaz. Page içindeki thing template tanımı olamaz; template dosyasının root'u bu rolü taşır (D3013). İşaretlemek geometry, yerleşim veya entry yazmaz. Diğer roller birbirini dışlamaz. Bir fill thing aynı zamanda instance olabilir; bir placeholder aynı zamanda fill thing olabilir (§7.6).

### 1.4 Site

1. Her satırın bir **site**'ı vardır: satırın yazıldığı dosya ve o dosyada satırı gövdesinde tutan thing.
2. Bundan şunlar çıkar:
   - bir instance'ın argument ve property satırlarının site'ı, instance'ın yazıldığı dosyada (host dosya) instance'ın kendisidir;
   - template root'un satırlarının site'ı template tanımındaki root'tur;
   - child thing'ler ve fill thing'ler, runtime'da nereye mount edilirlerse edilsinler, yazıldıkları dosyada kalır.
3. `$x`, `@name` ve custom event adları satırın site'ından çözülür ([05](05-expressions-types-functions.md), [06](06-behavior.md)).
4. `self` satırın runtime thing'idir. Bir instance'ın satırları ve template root'un satırları için bu, instance root'tur. `parent` runtime ağacındaki mantıksal parent'tır; bir fill thing'in `parent`'ı placeholder'dır (§7.5).

## 2. Template

### 2.1 Tanım

1. Template, `structure.template: true` taşıyan thing'dir. `structure.template` bir `boolean` leaf’tir; yokken ham değeri `none` kalır ve template rolü vermez.
2. Template bağımsız bir thing veya thing bileşimidir. `templates/<name>.dsn` tam bir root taşır; root'un adı dosya adıdır ve `structure.template: true` zorunludur (D3013). Tanım page'e ait değildir; page veya başka bir template onu `structure.instance` ile tekrar kullanır. Aynı thing `structure.screen: true` taşımaz.
3. `structure.template` static bir leaf'tir: değeri `true` ya da `false` literal'idir. Başka bir değer ve `structure.spread` girişi D2110'dur ([schema/00](schema/00-model.md)).
4. Template tanımlandığı yerde mount edilmez ve çizilmez; sadece instance'ları aracılığıyla var olur. Editor onu ayrı template çalışma alanında örnekleriyle çizer (§6). Bu çalışma alanı belgeye bir page veya root eklemez ([08](08-document-editor.md) §8.2).
5. Template root `structure.instance` taşımaz (D3014): template'ler template'ten türemez. Template'in gövdesindeki thing'ler instance olabilir.
6. Template root `structure.each` taşımaz (D3302). Çoğaltma instance'ın satırıdır (§8.4).
7. Template root `existence.mounted` taşıyabilir. Bu satır her instance için, o instance'ın argument'ları bağlandıktan sonra, template scope'unda değerlendirilir ([07](07-runtime.md)).

### 2.2 Interface

Bir template'in host'a açık yüzü üç parçadır:

| Parça | Nerede tanımlanır | Host nasıl kullanır |
|---|---|---|
| parameter'lar | root'un `structure.parameters`'ı | argument satırları (§4.2) |
| interface event'leri | root'un `events.custom`'ı | instance'ta `events.on.N` ([06](06-behavior.md)) |
| slot'lar | `structure.slot` taşıyan thing'ler | fill thing'ler (§7) |

Template'in iç thing'leri, onların state'i ve property'leri interface'e girmez. Instance onlara ulaşamaz ve onları değiştiremez (§3.5).

### 2.3 Kapalılık

Bir template tanımı sadece şunlara referans verebilir:

| Referans | Template alt ağacında |
|---|---|
| root'un parameter'ları ve onun alt ağacındaki thing'lerin declaration'ları | evet |
| kendi alt ağacında declare edilmiş custom event'ler ve yerleştirdiği template'lerin interface event'leri | evet |
| bu package'ın variable'ları (`var()`); bir library template'i library'nin kendi collection'larını okur ([04](04-state-data-contract.md) §7.1) | evet |
| `types.dsn` ve `contract.dsn` type'ları, direct dependency'lerin type'ları | evet |
| bu package'ın ve direct dependency'lerin asset'leri | evet |
| bu package'ın ve direct dependency'lerin template'leri, instance olarak | evet |
| `logic.functions` ve `invoke system.*` request'leri | evet |
| `close`, `navigate back`, `open url` | evet |
| capability okumaları (`self.…`, `parent.…`, `@x.…`) | evet |
| `@{…}` ile id araması | evet; package geneldir, library template'inde çalıştıran package'ın id index'ini arar ([05](05-expressions-types-functions.md)) |
| bir screen: `navigate NAME`, `open NAME` | hayır: D3006 |
| bir contract üyesi: `invoke member(…)`, `data.binding` | hayır: D3006 |
| `state.persistence` | hayır: D3007 |
| bağımsız tanım alt ağacının dışındaki `$` değerleri ve thing'ler | hayır: görünmezler ([05](05-expressions-types-functions.md)) |

Sonuçlar:
- Dışarıdaki değerler bir template'e sadece parameter ile, thing'ler sadece slot ile girer.
- Template host'a custom event ile bildirir. Data yüklemek, contract action'ı çağırmak, screen'e gitmek ve state saklamak screen'lerin işidir.
- Her template bir kez check ve compile edilir, tek başına çizilebilir ve bir library'de güvenle yayınlanabilir.
- Template'in içinde template'in kendi adı root'unu gösterir: `button` template'inde `@button` ([05](05-expressions-types-functions.md)).

### 2.4 Örnek

`templates/button.dsn`:

```dsn id=03-1 file=templates/button.dsn include=01-10
thing button
  appearance.fill.color: $variant == primary ? var(color.primary) : var(color.surface)
  interaction.pointer.click: emit press
  interaction.focus.focusable: true
  events.custom: [press]
  accessibility.role: button
  structure.template: true
  structure.parameters: { $label: text, $variant: primary | secondary = primary }
  structure.example: { label: "Save" }

  thing label
    content.text.value: $label
```

## 3. Instance

### 3.1 Tanım

1. Instance, `structure.instance` taşıyan thing'dir. Değeri static bir template referansıdır: bu package'ın template'i için `NAME` (`structure.instance: button`), bir direct dependency'ninki için `ALIAS::NAME` (`structure.instance: ui::button`).
2. Referans check zamanında çözülür. Bir ifade, koşullu değer ya da `structure.spread` girişi D2110'dur.
3. Referans `structure.template: true` taşıyan bir thing'i adlandırır; screen'i ya da başka bir şeyi adlandıran referans D3014'tür. Direct dependency olmayan alias D1106'dır.
4. Screen ya da template olarak işaretlenmiş bir thing instance olamaz (D3014); sıradan bir üst düzey thing instance olabilir.
5. Aynı template'in instance'ları birbirinden bağımsızdır. Her biri kendi parameter değerlerini, kendi state cell'lerini ve iç thing'lerinin kendi kopyalarını taşır.
6. Editor'de `structure.instance`'ın seçenekleri bu package'ın ve direct dependency'lerin template'leridir; argument satırlarının seçenekleri template'in parameter'larıdır ([08](08-document-editor.md) §8.5). Required parameter'lı bir template de seçenektir: `set(structure.instance, T)` required argument'ları birlikte yazar (§4.2).

### 3.2 Runtime'daki biçim

1. Bir instance runtime'da tek bir thing'dir, instance root. Onun satırları iki layer'dan gelir:
   - **template layer:** template root'un satırları; template scope'unda, instance'ın parameter değerleriyle değerlendirilir;
   - **instance layer:** instance'ın kendi satırları; host scope'unda, instance'ın site'ında değerlendirilir.
2. Template root'un child'ları instance root'un child'ları olur. Fill thing'ler placeholder'lara yerleşir (§7).
3. İki layer arasında leaf'ler §11'e göre çözülür, handler key'leri §5'e göre birleşir, declaration'lar hiç karşılaşmaz (§3.4).

### 3.3 Instance gövdesi

| Satır | İzin | Aksi |
|---|---|---|
| argument'lar | evet (§4.2) | parameter olmayan ad D3009, aynı argument iki kez D0106 |
| leaf, mode group, alias ve shorthand'li group satırları | evet; template root'unkileri leaf leaf override eder (§11) | |
| handler, trigger ve handle key'leri | evet; template'inkilere eklenir (§5) | |
| `state.local`, `state.derived`, `state.history` | evet; host tarafında ad tanımlar (§3.4) | |
| `data.binding`, `state.persistence` | sadece screen tanımının alt ağacında | D3006, D3007 |
| `structure.parameters`, `events.custom` | hayır | D3008 |
| `structure.each`, `structure.spread` | evet (§8, §9) | |
| `structure.slot.fill` | instance bir fill thing olduğunda (§7.3) | D3003 |
| `structure.slot`, `structure.slot.placeholder` | hayır | D3307 |
| `structure.template: true` | hayır | D3013 |
| `structure.example` | hayır | D3801 |
| child thing'ler | evet; hepsi fill thing'dir (§7.3) | D3003 |

### 3.4 Instance üzerindeki declaration'lar

1. Bir instance'ın `state.local`, `state.derived` ve `state.history` satırları (screen alt ağacında `data.binding` ve `state.persistence` de) host tarafında ad tanımlar. Bu adları instance'ın kendi satırları ve fill thing'leri görür ([05](05-expressions-types-functions.md)); template'in içi görmez. Argument satırları onları okuyamaz, çünkü argument'lar instance var olmadan değerlendirilir (D3004, §4.2).
2. Bu declaration'lar template root'un declaration'larıyla birleşmez, onları override etmez ve gölgelemez: iki scope hiç karşılaşmaz. Aynı adın iki layer'da da declare edilmesi D1001 değildir.
3. Instance'ta `structure.parameters` ve `events.custom` D3008'dir.

### 3.5 Template'in içi kapalıdır

1. Instance sadece template root'un leaf'lerine değer verebilir. Template'in iç thing'lerine hiçbir satırla ulaşamaz. Template, iç thing'lerinin değişebilecek yanlarını parameter ya da `var()` ile açar.
2. Instance'ın satırları aynı template'in daha derindeki instance'larına, örneğin recursion'ın alt seviyelerine, ulaşmaz.
3. Instance'ın yazdığı child'ların hepsi fill thing'dir (§7).
4. Template'in iç state'ini dışarıdan `.$x` ile okumak D1102'dir ([05](05-expressions-types-functions.md)).

### 3.6 Örnek

Bir screen’in içinde, §2.4'teki `button`'ın bir instance'ı:

```dsn id=03-2 file=pages/fixture.dsn wrap=child include=03-1 fixture=simple-actions
thing save
  label: "Save"
  variant: primary
  events.on.press: invoke saveDraft()
  structure.instance: button
```

## 4. Parameter'lar ve argument'lar

### 4.1 Parameter'lar

1. Parameter'lar root'un `structure.parameters` declaration'ıyla tanımlanır. Entry biçimi `$name: T [= c]`'dir ([04](04-state-data-contract.md)).
2. `structure.parameters` sadece `structure.template` ya da `structure.screen` ile işaretlenmiş thing'de olur. Instance'ta D3008, başka her thing'de D3015'tir.
3. Her parameter'ın type'ı yazılır (D3010).
4. Default bir sabittir ([05](05-expressions-types-functions.md) §5.9; D3010).
5. Üç tür parameter vardır:

   | Tür | Yazım | Argument verilmezse |
   |---|---|---|
   | required | optional olmayan type, default yok | D3001 |
   | default'lu | optional olmayan type, `= c` | default |
   | optional | `T?` ya da `any`, default yok | `none` |

   `any` `none`'ı tuttuğu için optional bir type'tır ([05](05-expressions-types-functions.md) §12 madde 1). Optional bir parameter default alamaz (D3010).
6. Template içinde parameter `$name` ile okunur. `bind` olmayan parameter salt okunurdur; ona yazmak D2706'dır.
7. Parameter her type'ı alabilir; sadece `action` type'ı hiçbir source'ta yazılamaz (D2410). `source<T>` ve `handle<T>` parameter'ları salt okunurdur; bir template bir status'ü böyle gösterir.

### 4.2 Argument'lar

1. Argument, instance gövdesindeki tek segmentli satırdır: `label: "Save"`. Adı parameter'ın `$`'sız adıdır.
2. Argument satırı sadece `structure.instance` taşıyan thing'de olur (D3009).
3. Her argument template'in bir parameter'ını adlandırır (D3009). Aynı argument'ı iki kez yazmak D0106'dır.
4. Argument'ı olmayan required parameter D3001'dir.
5. Değer bir ifadedir ([05](05-expressions-types-functions.md)); bir action D2707'dir. Beklenen type:
   - required parameter için T; optional bir değer D2301'dir;
   - default'lu ya da optional parameter için T?.

   Uymayan değer D2406'dır.
6. Değer instance'ın site'ında, host scope'unda değerlendirilir. Instance'tan önce değerlendirildiği için ([07](07-runtime.md) §8.2) instance'ın kendi `state.local`, `state.derived` ve `data.binding` declaration'larını okuyamaz (D3004). Instance `structure.each` taşıyorsa her copy için ayrı değerlendirilir. Değer reaktiftir: okuduğu değerler değişince parameter'ın değeri de değişir ([07](07-runtime.md)).
7. Değer `none` olursa parameter atanmamış sayılır: default'lu parameter default'unu, optional parameter `none`'ı alır. Required bir parameter `none` almaz: optional bir değer D2301'dir (madde 5), `any` bir değerden runtime'da gelen `none` cast'te başarısız olur (R7006, [05](05-expressions-types-functions.md) §12 madde 2) ve argument başarısız sayılır ([07](07-runtime.md)). `none`'ı satırın bütün değeri olarak yazmak D2112'dir.
8. Runtime'da başarısız olan argument'ın sonucu [07](07-runtime.md)'dedir. Error-tolerant editing'de eksik bir required argument [08](08-document-editor.md)'dedir.
9. **Editor.** `set(structure.instance, T)` komutu T'nin her required parameter'ı için bir argument satırı da yazar. Değer T'nin ana örneğinin argument'larındaki alandır (§6 madde 1, 3); alan yoksa engine değer üretmez; argument açıkça tamamlanmalıdır. Recursive instance aynı kuralı izler. `bind` parameter'larının argument'ları (bir lvalue, §4.3) ve örnek değeri olmayan parameter'larınki komutun değeriyle birlikte değer kurmayla kurulur; seçenek bu argument'lar tamamlanabildiğinde sunulur ([08](08-document-editor.md) §8.3 madde 8, §8.6). Komutun geçerliliği bu satırlarla birlikte bütün sonucuna göre değerlendirilir ([08](08-document-editor.md) §8.4).

### 4.3 `bind`

1. `bind` sadece bir parameter type'ının en başında olur: `bind T`, `bind T?` (D0118).
2. Screen parameter'ı `bind` olamaz (D3011): bir screen'in çağıran cell'i yoktur.
3. `bind`; `thing`, `source<…>`, `handle<…>`, `file`, `expr` ya da bunlardan birini içeren bir type'ı saramaz (D2410).
4. `bind T` parameter'ının argument'ı, declared type'ı T'ye eşdeğer olan bir lvalue'dur (D3002, eşdeğerlik: [05](05-expressions-types-functions.md)).
   - Eşdeğerlik son hücrenin bildirilmiş tipine bakar. Optional bir bağlantı veya dalın narrowing olgusu hücrenin bu tipini değiştirmez; okumanın tipi ayrıca optional olabilir ([05](05-expressions-types-functions.md) §9 madde 4).
   - **Covariant istisna.** `bind symbol`, `bind symbol?`, `bind any` ve `bind any?` type'ı assignable olan her lvalue'yu kabul eder.
   - Bu parameter'lardan geçen her yazım runtime'da argument lvalue'sunun declared type'ına göre denetlenir. Uymayan yazım R7006'dır: bir action'ın yazımı savepoint'ini geri alır, built-in bir yazım atılır.
5. `bind` parameter'ı host cell'inin takma adıdır. Onu okumak host cell'ini okur; ona yazmak host cell'ine hemen yazar. Onu içteki bir `bind` parameter'ına geçirmek aynı cell'i iletir, her derinlikte.
6. Argument lvalue'su her okumada ve her yazımda host scope'unda yeniden değerlendirilir; index ve selector ifadeleri güncel değerleri okur.
   - Bir yere çıkmayan okuma, parameter type'ı optional ise `none` verir, değilse R7012'dir.
   - Bir yere çıkmayan yazım R7002'dir.
7. Argument verilmezse instance özel bir cell tutar. Cell default ile, optional parameter'da `none` ile başlar. Default'u olmayan, optional olmayan bir `bind` parameter'ı required'dır (D3001).
8. Bir instance'ın iki `bind` argument'ı aynı lvalue olamaz, biri diğerinin prefix'i de olamaz (D1103). Böylece template içinde bir `bind` parameter'ına yazmak başka birini değiştirmez.

### 4.4 Gelenek

Library template'leri ve spec örnekleri tek bir geleneği izler; checker bunu zorlamaz.
- Kararı host'a ait işler için template bir custom event emit eder: `press`, `choose`, `dismiss`.
- `bind` sadece template'in kendisinin gösterip düzenlediği state içindir: bir input'un değeri, açık bir menünün yolu, bir switch'in durumu.
- Template callback almaz, çünkü `action` type'ı yazılamaz (D2410). Host'a `emit` ile bildirir, host `events.on.N` ile tepki verir.

### 4.5 Örnek

`templates/switch.dsn`:

```dsn id=03-3 file=templates/switch.dsn
thing switch
  geometry.size.width: 40
  geometry.size.height: 24
  appearance.fill.color: $checked ? #0D99FF : #D9D9D9
  appearance.border.radius: 12
  interaction.pointer.click: toggle $checked
  interaction.focus.focusable: true
  accessibility.role: switch
  accessibility.label: $label
  accessibility.state.checked: $checked
  structure.template: true
  structure.parameters: { $checked: bind boolean = false, $label: text }
  structure.example: { label: "Wi-Fi" }
```

`pages/settings.dsn`:

```dsn id=03-4 file=pages/settings.dsn include=03-3
page settings

thing settings
  state.local: { $wifi = true }
  structure.screen: true

  thing wifi
    checked: $wifi
    label: "Wi-Fi"
    structure.instance: switch
```

`toggle $checked` host'taki `$wifi`'ı yazar. `checked` argument'ı olmayan bir instance kendi cell'ini tutar; cell `false` ile başlar.

## 5. Handler birleşimi

1. Bir instance root'unda template layer'ın ve instance layer'ın handler, trigger ve handle key'leri birlikte bulunur. Bir layer diğerinin key'ini kaldırmaz ve değiştirmez.
2. Bir olay instance root'ta eşleşen key'leri çalıştırırken önce template layer'ınkiler, sonra instance layer'ınkiler çalışır; her layer içinde canonical key sırasıyla. Eşleşme, dispatch sırası ve listener'lar [06](06-behavior.md)'dadır.
3. Aynı canonical key text'i iki layer'da da bulunabilir. İkisi de çalışır, önce template'inki. Instance template'in davranışına sadece ekleme yapar.
4. Bu kural her handler sınıfı için geçerlidir: ontology event key'leri, `events.on.*`, `events.capture.*`, `events.listen.*`, `logic.when(…)`, `lifecycle.*`, `network.stream(…)` ve `network.response(…)`.
5. Her key'in değeri kendi savepoint'inde ve kendi layer'ının scope'unda çalışır. Template layer'ındaki bir `stop` ya da `prevent`, aynı thing'deki instance layer key'lerinin çalışmasını engellemez ([06](06-behavior.md)).
6. Key tekliği bir layer içindedir. Bir gövdede aynı key'in iki kez yazılması D0106, aynı olayı seçen iki farklı key D3707'dir. İki layer arasında bu kodlar uygulanmaz.
7. Editor, instance'ın bu key'e ait satırında template layer'ının handler'ının da çalıştığını gösterir ([08](08-document-editor.md)).
8. Declaration key'leri birleşmez (§3.4). Leaf'ler §11'e göre override edilir.

`pages/editor.dsn`:

```dsn id=03-5 file=pages/editor.dsn include=03-1 fixture=simple-actions
page editor

thing editor
  state.local: { $dirty = true }
  structure.screen: true

  thing save
    label: "Save"
    interaction.pointer.click: set $dirty = false
    events.on.press: invoke saveDraft()
    structure.instance: button
```

Bir tıklamada önce template'in `interaction.pointer.click: emit press` satırı, sonra instance'ın `set $dirty = false` satırı çalışır. Emit edilen `press`, dispatch bitince instance'ın `events.on.press` satırını çalıştırır.

## 6. `structure.example`

1. Bir template ya da screen root'u `structure.example` taşıyabilir. Değeri root'un **örnekleri**dir: editor'ün tanımın çalışma alanında yan yana çizdiği adlı durumlar. İki biçimi vardır:
   - **Record biçimi.** Root'un parameter'ları için sabit argument değerlerinden oluşan bir record: `structure.example: { label: "Save", variant: primary }`. Adı olmayan tek bir örnektir.
   - **List biçimi.** Her biri bir `desen::Example` record'u olan örneklerin listesi ([08](08-document-editor.md) §9.2), yazıldığı sırayla:

     ```dsn id=03-named-examples file=templates/tool-button.dsn wrap=template-properties scope=example-parameters
     structure.example: [
       { name: inactive, arguments: { label: "Select" } },
       { name: active, arguments: { active: true, label: "Select" } },
       {
         name: hovered,
         arguments: { label: "Select" },
         forced: { tool-button: { interaction.pointer.hovered: true } },
       },
     ]
     ```

   Listenin ilk örneği root'un **ana örneği**dir; record biçimi tek bir ana örnektir. Boş bir list, örneği olmayan bir root gibidir.
2. `structure.example` sadece `structure.template` ya da `structure.screen` ile işaretlenmiş thing'de olur (D3801).
3. **Argument'lar.** Record biçiminin ve bir örneğin `arguments`'ının alanları parameter adlarıdır, `$` olmadan. Beklenen type, her parameter için bir alanı olan ve her alanı yazılmayabilen record type'ıdır; bir alanın type'ı parameter'ın `bind`'sız type'ıdır. Parameter olmayan alan D2401, uymayan değer D2406'dır.
4. **Sabitler.** Bütün değerler sabittir ([05](05-expressions-types-functions.md) §5.9). Sabit argument'lı saf bir function çağrısı da sabittir; literal'i olmayan bir değer böyle yazılır: `time("2026-01-01T00:00:00Z")`. `structure.example` static bir leaf'tir: sabitlerden oluşmayan bir değer ya da `structure.spread` girişi D2110'dur.
5. **Bir örneğin alanları.** `name` dışındakiler yazılmayabilir.

   | Alan | Değeri | Page'in çiziminde |
   |---|---|---|
   | `name` | bir NAME | örneğin adı ve identity adımı ([08](08-document-editor.md) §6.2) |
   | `environment` | `desen::Environment` | örneğin ekran ortamı; `viewport` ölçüsü ve safe-area dahil ([08](08-document-editor.md) §9.1) |
   | `arguments` | madde 3 | root'un parameter değerleri |
   | `states` | `"<yol>@state.local:$x"` → değer | `state.local` entry'lerinin başlangıç değerleri |
   | `forced` | `"<yol>"` ya da `"*"` → readout path'i → değer | readout'lar: hover, press, focus, seçim, layout ([08](08-document-editor.md) §9.1 madde 3) |

6. **Yol.** Bir `states` ya da `forced` key'inin yolu, örneğin ait olduğu bağımsız üst düzey thing’in alt ağacındaki bir thing’in identity’sinin `#`'ten sonraki kısmıdır ([08](08-document-editor.md) §6.1): root'un adı (`tool-button`), child'lar için `/` ile devamı (`"property-row/field"`), `structure.each` altındaki bir copy için adımına eklenen copy key'i (`"list/row[\"a\"]"`, [08](08-document-editor.md) §6.2). Örnek sadece kendi tanım alt ağacındaki thing’leri adlandırır; aynı page’deki diğer root’lara erişmez; yerleştirdiği template'lerin içi kapalıdır (§3.5). `forced`'daki `"*"` çizilen her node'dur.
7. **Kontroller.**
   - Bir root'un iki örneği aynı adı taşımaz (D3805). Bir örneğin bilinmeyen bir alanı D2401, `name`'i olmayan bir örnek D2406'dır.
   - `states`'teki bir değerin beklenen type'ı entry'nin type'ı, `forced`'dakinin readout'un type'ıdır; uymayan değer D2406'dır. `forced`'da readout olmayan bir path D2104, bilinmeyen bir path D2102'dir.
   - Örneğin ait olduğu tanım alt ağacındaki bir thing’i ya da o thing’de yazılmış bir `state.local` entry’sini adlandırmayan bir key D3806 uyarısıdır ve çizimde etkisizdir. Bir adım copy key'ini tam olarak thing'i `structure.each` taşıdığında taşır; taşımayan ya da gereksiz taşıyan bir yol da D3806'dır. Copy key'lerinin değeri data'ya bağlı olduğundan kontrol edilmez.
8. **Anlamı sadece editor'dedir:** page'in canvas'ı ([08](08-document-editor.md) §8.2, §9) ve yeni bir instance'ın required argument'larına başlangıç değeri (§4.2 madde 9). Runtime'da ve instance'larda hiçbir etkisi yoktur; yazılmış bir argument satırı `structure.example` sonra değişse de değişmez. Argument satırları sadece instance'larda yazılır. Bir örneğin state'i bir sunumdur, bir eylem değildir: hiçbir şey çalıştırmaz ve hiçbir şey açmaz.
9. **Parameter değerleri.** Bir örneğin çiziminde her parameter değerini bu sırayla alır:
   1. örneğin `arguments`'ındaki, record biçiminde record'daki, `none` olmayan alanı;
   2. default'u;
   3. optional ise `none`.

   Engine gerekli parameter için sıfır değer üretmez.

   Bir required parameter'a bir örnekte değer bulunamazsa o örneğin root'u child'sız çizilir ve check D3804 uyarısını verir.
10. Bir `bind` parameter'ı çizimde özel bir cell'dir; cell bu sırayla bulunan değerle başlar.
11. Slot'lar çizimde fallback'lerini gösterir (§7.4).
12. **Ekran ortamı.** Her örnek kendi `environment` değerini taşır. Aynı Screen masaüstü ve telefon örneklerinde farklı `viewport` ölçülerine sahip olabilir. Ölçüler tasarımcının yazdığı örnek verisidir; çalışan Screen’in geometry’sini ya da gerçek pencereye uyumunu değiştirmez. Ortam, Properties’te aynı `structure.example` değeri içinde düzenlenir.
13. **Editor.** Örnekler bir satırın değeridir: `set(S@structure.example, …)` bütün değeri yazar. Yeni bir örneğin adı `example-<n>`'dir ([08](08-document-editor.md) §8.7). Her örneğin ayrı çizilmesi, identity'si ve yerleşimi [08](08-document-editor.md) §6.2, §9.1 ve §9.5'tedir.

## 7. Slot'lar

### 7.1 Path'ler

1. `structure.slot` bir group'tur. `symbol?` type'ındaki shorthand'i `structure.slot.placeholder` leaf'ini kapsar.
2. `structure.slot.fill` bir `symbol?` leaf'idir; default'u `none`'dır ve `default` slot'u demektir.
3. İkisi de static leaf'tir: değer bir symbol literal'idir (D2110).
4. `structure.slot` ve `structure.slot.placeholder` aynı leaf'i yazar. Bir thing'de ikisi birlikte D2103'tür. Row'lar: [schema/05](schema/05-motion-responsive-system-structure.md).

### 7.2 Placeholder'lar

1. Placeholder, bir template tanımında `structure.slot: NAME` taşıyan thing'dir. Template root da placeholder olabilir.
2. Template alt ağacı dışındaki bir placeholder D3301’dir.
3. Bir template'te her placeholder adı bir kez geçer (D3301).
4. Bir instance root placeholder olamaz (D3307).
5. Placeholder'ın kendisi ya da template içindeki bir ancestor'ı `structure.each` taşıyamaz (D3308).
6. Placeholder hiçbir zaman required değildir. Kendi child'ları fallback içeriğidir.
7. `default` adlı placeholder, instance'ın işaretsiz fill thing'lerini alır.

### 7.3 Fill thing'ler

1. Bir instance'ın gövdesine doğrudan yazılan her child thing bir fill thing'dir.
2. Fill thing'in `structure.slot.fill` leaf'i doldurduğu slot'u adlandırır. Atanmamışsa `default` slot'unu doldurur. `structure.slot.fill: default` yazmak D3309'dur.
3. Şunlar D3003'tür:
   - bir instance'ın gövdesine doğrudan yazılmamış bir thing'de `structure.slot.fill`;
   - template'in bir placeholder'ı olmayan bir slot adı;
   - template'in `default` placeholder'ı yokken işaretsiz bir fill thing.

### 7.4 Sıra ve fallback

1. Bir slot'un fill thing'leri placeholder'ın child'ları olur, yazıldıkları sırayla.
2. Placeholder'ın fallback'i sadece hiçbir fill thing o slot'u adlandırmadığında mount edilir. Bu statik bir testtir: hiç copy üretmeyen bir `structure.each` fill'i ya da `existence.mounted`'ı `false` olan bir fill de fill sayılır.
3. Fill varken placeholder'ın kendi child'ları mount edilmez.

### 7.5 Scope, ağaç ve bubbling

1. Fill thing'ler adları yazıldıkları dosyada, kendi site'larından çözer (§1.4). İçlerinde `self` o fill thing'dir.
2. Runtime ağacında üst seviyedeki bir fill thing'in parent'ı placeholder'dır. Layout, `parent`, capability okumaları ve bubbling bu ağacı izler.
3. Fill içeriğinden çıkan event'ler placeholder'dan başlayıp template'in içinden template root'a, oradan host'a bubble eder.
4. Template fill thing'lere statik olarak ulaşamaz: onları `@name` ile adlandıramaz, state'lerini okuyamaz. Placeholder'ın `structure.children` readout'u onları içerir.

### 7.6 Forwarding

Bir thing iki leaf'i birlikte taşıyabilir: içteki bir instance'ın slot'unu doldurur ve dıştaki template'in placeholder'ıdır. İçteki fill statik olarak dolu olduğundan içteki fallback hiç görünmez; dıştaki instance fill vermediğinde dıştaki placeholder'ın kendi fallback'i görünür.

`templates/card.dsn`:

```dsn id=03-6 file=templates/card.dsn
thing card
  structure.template: true

  thing header
    structure.slot: header

  thing body
    structure.slot: default
```

`templates/settings-card.dsn`, kendi `actions` slot'unu `card`'ın `header` slot'una iletir:

```dsn id=03-7 file=templates/settings-card.dsn include=03-6
thing settings-card
  structure.template: true

  thing frame
    structure.instance: card

    thing actions
      structure.slot: actions
      structure.slot.fill: header
```

`pages/prefs.dsn`:

```dsn id=03-8 file=pages/prefs.dsn include=03-7,03-1 fixture=simple-actions
page prefs

thing prefs
  structure.screen: true
  thing panel
    structure.instance: settings-card

    thing save
      label: "Save"
      events.on.press: invoke savePrefs()
      structure.slot.fill: actions
      structure.instance: button
```

## 8. `structure.each`

### 8.1 Biçim

`structure.each: source [as $x[, $i]] [key e]` bir thing'i source'un her elemanı için bir copy olarak çoğaltır. Sıradan bir property satırıdır ve ontology sırasıyla yazılır. Sözdizimi [01](01-syntax.md)'dedir.

### 8.2 Source ve alias'lar

1. Source `list<T>`, `map<T>` ya da bunların optional'ı type'ındadır (D2406). `none` hiç copy üretmez.
   - Source'un type'ı sentezlenir ([05](05-expressions-types-functions.md) §5.1, §5.5). Bir list literal'inin type'ı `list<J>`'dir; J item type'larının join'idir.
   - Bu yüzden symbol'lerden oluşan bir list literal'inin eleman type'ı member'larının union'ıdır: `[select, add]` bir `list<select | add>`'dir ve alias'ın type'ı `select | add`'dir.
   - Alias üzerinde bu member'ların hepsini kapsayan bir `match` kapsayıcıdır; `_` gerekmez ([05](05-expressions-types-functions.md) §10).
2. Alias'lar elemanı ve index'i adlandırır:
   - `as` yazılmazsa eleman `$item`, index `$index`'tir.
   - `as $item` ve `as $item, $index` geçerlidir ve `as`'sız yazıma eşdeğerdir: aynı iki adı tanımlar.
   - Başka her `as` sadece yazdığı adları tanımlar: `as $x` elemanı `$x` adlandırır ve index'e ad vermez; `as $x, $i` elemanı `$x`, index'i `$i` adlandırır. Bu `structure.each` o zaman `$item` ve `$index` tanımlamaz.
   - List'te index 0'dan başlayan sıradır (`number`). Map'te eleman değerdir, index key'dir (`text`).
   - `as $item` ile `as`'sız yazım iki ayrı belgedir; `desen fmt` ve editor birini ötekine çevirmez ([08](08-document-editor.md) §5.1).
3. Alias'lar thing'in bütün satırlarında görünür: argument'lar, `key` ifadesi, `existence.mounted` dahil her property değeri, declaration değerleri, handler değerleri ve key argument'ları. Descendant'larda da görünürler. Arama sırası [05](05-expressions-types-functions.md) §6.1'dedir.
4. `$item` sadece bir `structure.each`'in eleman alias'ı, `$index` sadece index alias'ı olarak yazılır. Onları başka bir yerde, örneğin bir declaration'da, bir `let`'te, bir action `each`'inde ya da bir lambda parametresinde declare etmek D1005'tir.
5. Görünen bir adı yeniden kullanan alias D1001'dir. Dıştaki bir `structure.each` `$item`'ı tanımlıyorsa, `as`'sız ya da `as $item` ile yazılmış iç içe bir `structure.each` onu gölgeleyeceği için D1001'dir; içteki başka bir ad seçer.

### 8.3 Key'ler

1. Default key:
   - `key f` ile declare edilmiş bir named type'ın elemanları için `f` alanı;
   - `text`, `number`, `boolean`, `color`, `symbol` ya da symbol union elemanlar için elemanın kendisi;
   - map için map key'i.
2. Başka her eleman type'ı açık bir `key` ister: key'siz record'lar, list'ler, optional elemanlar ve `any` (D3302).
3. `key` ifadesinin type'ı `text`, `number` ya da `symbol`'dür (D2406). `key $i` geçerlidir.
4. Default key'e eşit açık bir key D3304 uyarısıdır. `desen fmt` key eklemez ve silmez.
5. Runtime'da iki eleman aynı key'i taşırsa sadece ilki mount edilir: R7003.
6. Copy'ler key ile eşlenir. Sıra değişince copy'ler taşınır ve state'lerini korur ([07](07-runtime.md)).

### 8.4 Yer

1. Screen ya da template olarak işaretlenmiş bir thing `structure.each` taşımaz (D3302). Sıradan bir üst düzey thing taşıyabilir.
2. Bir instance `structure.each` taşıyabilir: her eleman için bir instance oluşur.
3. Bir placeholder `structure.each` altında olamaz (D3308).

### 8.5 Copy başına değerlendirme

1. Thing'in bütün satırları, argument'ları, `existence.mounted`'ı ve fill thing'leri dahil, her copy için ayrı değerlendirilir. Bir copy'nin `existence.mounted`'ı o copy'nin alias'larını okur.
2. Tekrarlanan bir thing'e onun dışından yapılan referans copy key ister (D1003, [05](05-expressions-types-functions.md)).
3. Copy'lerin runtime identity'si [08](08-document-editor.md)'dedir.

### 8.6 Örnek

`pages/drafts.dsn`; `drafts()` bir contract data üyesi, `Draft` ise `key id` ile declare edilmiş bir contract type'ıdır:

```dsn id=03-9 file=pages/drafts.dsn include=01-7,03-1,03-15
page drafts

thing drafts
  layout.flow: vertical
  data.binding: { $drafts = drafts() }
  navigation.route: "/drafts"
  structure.screen: true

  thing row
    label: $draft.title
    events.on.press: navigate draft { id: $draft.id }
    structure.instance: button
    structure.each: $drafts.value as $draft
```

Symbol'lerden oluşan bir source'ta `$tool`'un type'ı `select | add`'dir; `match` `_` olmadan kapsayıcıdır (§8.2):

```dsn id=03-10 file=pages/fixture.dsn wrap=child include=03-1
thing tool
  label: match $tool { select: "Select", add: "Add" }
  structure.instance: button
  structure.each: [select, add] as $tool
```

## 9. `structure.spread`

1. `structure.spread` bir `map<any>` leaf’idir; yokken `none` kalır ve hiçbir property uygulamaz. Key'leri tam, noktalı path'lerdir; değerleri bu path'lere uygulanır. Editor'ün canvas'ı bir belgeyi bununla çizer.
2. Uygulanan key'ler: leaf, mode group, alias ve shorthand'i olan group path'leri. Group ve alias key'leri kapsadıkları leaf'lere açılır ve coverage kuralı geçerlidir ([schema/00](schema/00-model.md)).
3. Uygulanmayan key'ler ve değerler:
   - bilinmeyen path'ler, `structure.*`, `existence.mounted`, readout'lar, handler ve declaration key'leri, construct'lar, alternative'ler ve shorthand'siz group'lar;
   - `expr` ya da function değerleri;
   - runtime cast'ten sonra leaf'in type'ına uymayan değerler.

   Literal bir map'te bunlar D2106'dır; static bir leaf'in key'i D2110'dur. Runtime'da oluşan bir map'te bu girişler atlanır ve R7015 uyarısı verilir.
4. Değer dönüşümleri:
   - thing type'lı leaf'ler (`geometry.position.anchor.to`, `accessibility.relations.*`) `text` kabul eder; değer runtime'da `@{text}` gibi çözülür;
   - asset type'lı leaf'ler bir symbol ya da `"stem"`, `"alias::stem"` biçiminde bir text kabul eder;
   - bir bind leaf spread'den tek yönlü değer alır.
5. Değeri `none` olan bir giriş kapsadığı leaf'leri atanmamış bırakır; leaf bir sonraki kaynağa düşer (§11.2).
6. Literal bir map'te aynı coverage'la ortak bir leaf'i yazan iki key D2103'tür. Runtime'da oluşan bir map'te map sırasında sonra gelen key kazanır ve R7016 uyarısı verilir.
7. Spread aynı layer'ın açık satırlarından zayıftır (§11.1). Template root'un ve instance'ın spread'leri ayrı kaynaklardır: instance'ın `structure.spread` satırı template root'unkinin yerini almaz, onun üstünde yer alır.
8. Map'ten çıkan bir key bir sonraki yeniden hesaplamada artık uygulanmaz.

## 10. Recursion

1. Bir template'in gövdesinde, doğrudan ya da başka template'ler üzerinden, kendisinin bir instance'ının bulunması `structure.recursion`'dır.
2. Bir instance **guard'lı**dır: kendisi ya da template tanımındaki bir ancestor'ı `structure.each` ya da literal olmayan bir `existence.mounted` taşıyorsa.
3. Template instance graph'ında her template'ten, gövdesindeki instance'ların template'lerine bir kenar gider. Bu graph'taki her döngü en az bir guard'lı instance'tan geçer; geçmeyen döngü D3303'tür.
4. Derinliği data belirler. Engine'in recursion sınırı aşılınca instance mount edilmez ve R7204 verilir ([07](07-runtime.md)).
5. Recursive bir template'in alt seviyeleri instance satırlarıyla değiştirilemez (§3.5). Onları parameter'lar ya da `var()` değiştirir.

`templates/node-view.dsn`; `Node`, `types.dsn`'de `key id` ile declare edilmiş ve `id: text`, `properties: map<any>`, `children: list<Node>` alanları olan bir type'tır:

```dsn id=03-11 file=templates/node-view.dsn fixture=node-type
thing node-view
  identity.id: $node.id
  geometry.position: $node.properties["geometry.position"] == fixed ? absolute : none
  structure.template: true
  structure.parameters: { $node: Node }
  structure.spread: $node.properties

  thing child
    node: $child
    structure.instance: node-view
    structure.each: $node.children as $child
```

`identity.id` satırı spread'deki aynı key'i yener. `geometry.position` satırı spread girişini sadece koşul tuttuğunda override eder; diğer durumda `none` olur ve spread girişi uygulanır.

## 11. Property önceliği

### 11.1 Kaynaklar ve rank'ler

Bir thing T'nin bir leaf'i L için **kaynak**, L'yi doğrudan ya da bir group veya alias üzerinden kapsayan bir property satırı ya da spread girişidir. Kaynaklar zayıftan güçlüye şu rank'lerdedir:

| Rank | Kaynak |
|---|---|
| 1 | Atanmamış (`none`); engine kaynağı yok |
| 2 | template root'un `structure.spread` girişleri |
| 3 | template root'un property satırları |
| 4 | T'nin kendi `structure.spread` girişleri |
| 5 | T'nin kendi property satırları |

Rank 2 ve 3 sadece bir instance root'ta vardır. Instance olmayan bir thing'in kaynakları 1, 4 ve 5'tir.

### 11.2 Bir leaf'in çözümü

1. Aday kaynaklar rank'e göre güçlüden zayıfa sıralanır. Aynı rank içinde coverage'ı küçük olan önce gelir ([schema/00](schema/00-model.md)).
2. Değeri `none` olmayan ilk aday L'yi belirler. [language.md](../language.md)'nin "atanmamış" property'si katmanlarla böyle çalışır: `none` veren ya da hiç yazılmamış bir satır L'yi atamaz, L bir sonraki kaynağı (template root'un satırı, `structure.spread`) alır; hiçbir kaynak kalmadığında leaf atanmamış kalır (madde 4).
3. İfadesi runtime'da başarısız olan aday L'yi bu değerlendirme için `none` bırakır. Daha zayıf bir kaynağa düşülmez.
4. Hiçbir aday L'yi belirlemezse L `none` okunur.
5. Bir mode group bir leaf gibi çözülür. Bir alternative'in configuration leaf'leri de leaf gibi çözülür ve sadece o alternative seçiliyken etkilidir.
6. Aynı rank'te, eşit coverage'la ortak bir leaf'i yazan iki kaynak D2103'tür. Bu kontrol property satırlarına ve tek bir literal spread map'ine uygulanır.

### 11.3 Sonuçlar

1. Rank coverage'dan önce gelir. Instance'ın bir group satırı template root'un bir leaf satırını yener.
2. Instance template root'un leaf'lerini override eder; template'in iç thing'lerini override edemez (§3.5). Template'in değerine eşit bir instance satırı da bir override'dır: template'in değeri sonra değişirse instance kendi değerini korur. Editor tasarımcının açıkça yazdığı bir satırı, özellikle bir instance override'ını, hiçbir zaman kendiliğinden silmez ([08](08-document-editor.md) §8.10).
3. Handler, trigger ve handle key'leri önceliğe girmez; birleşirler (§5). Declaration key'leri hiçbir şeyi override etmez (§3.4).
4. Static leaf'ler koşullu olamaz ve spread'den gelemez (D2110). Template'lik, instance'lık, slot işaretleri, `structure.example` ve route'lar hiçbir zaman koşullu değildir.
5. `existence.enabled`, `existence.visible` ve `state.mode` gibi effective leaf'lerin ancestor'lardan miras alınması bu çözümden sonra gelir ([schema/00](schema/00-model.md)).

### 11.4 Koşullu değerler

Sadece bir koşul altında geçerli olan değer, kendi satırında bir ifadedir: `? :`, `match` ya da guard `match`. Değerin uygulanmaması gereken durumda ifade `none` verir ve leaf bir sonraki kaynağa düşer.

```dsn id=03-12 file=pages/fixture.dsn wrap=child
thing toolbar
  layout.distribution.padding: $compact ? 16 : none
  layout.distribution.padding.top: $compact ? none : 0
  state.local: { $compact = false }
```

`$compact` tuttuğunda `top` satırı `none` olur ve `top` group satırından 16 alır. Tutmadığında `top` 0'dır, group satırı ise her kenar için `none`'dır.

### 11.5 Örnek

`templates/chip.dsn`:

```dsn id=03-13 file=templates/chip.dsn
thing chip
  layout.distribution.padding: 8
  layout.distribution.padding.top: 4
  appearance.border.radius: 6
  structure.template: true
```

Bir instance:

```dsn id=03-14 file=pages/fixture.dsn wrap=child include=03-13
thing tag
  layout.distribution.padding: 12
  appearance.border.radius: self.interaction.pointer.hovered == true ? 12 : none
  structure.instance: chip
```

- Dört kenarın padding'i 12'dir: rank 5'teki group satırı, rank 3'teki `top` satırını da yener.
- Pointer üstündeyken radius 12'dir. Değilken instance satırı `none` olur ve radius template'in 6'sına düşer.

## 12. Screen'ler

1. Screen, bir page'in `structure.screen: true` taşıyan üst düzey thing'idir. Property static bir boolean’dır; yokken `none` kalır ve screen rolü vermez. Screen'in adı page'in adından bağımsızdır. `navigate` ile navigation stack'ine bir destination olarak, `open` ile bir overlay layer'ı olarak mount edilir. Stack'te ya da layer'ında kaldığı sürece mount'lu kalır ([07](07-runtime.md)).
2. Screen instance edilemez (D3014). Sadece screen'ler navigation destination'ı olur; template'ler olmaz.
3. Screen parameter'ları `structure.parameters` ile tanımlanır ve şunlardan dolar:
   - `navigate NAME { … }` ve `open NAME { … }` record'u ([06](06-behavior.md));
   - route segment'leri ve query parameter'ları (§14);
   - editor'ün çiziminde örneklerin argument'ları (§6).
4. `navigate` ve `open` record'u screen'in argument'larıdır ve argument gibi check edilir: eksik required parameter D3001, parameter olmayan alan D3009, uymayan değer D2406'dır. Record'da `none` olan alan parameter'ı atanmamış bırakır (§4.2 madde 7).
5. Screen parameter'ı `bind` olamaz (D3011).
6. Şunlar sadece screen tanımının alt ağacında olur: `data.binding`, bir contract üyesine `invoke`, `navigate NAME`, `open NAME` (D3006) ve `state.persistence` (D3007).
7. Screen root:
   - `structure.instance` taşımaz (D3014);
   - `structure.each` taşımaz (D3302);
   - `existence.mounted` taşımaz (D3012);
   - placeholder olamaz (D3301).
8. `navigation.route`, `navigation.transition` ve `system.window.title` sadece screen root'ta olur (D3401). Row'lar: [schema/04](schema/04-state-logic-data.md), [schema/05](schema/05-motion-responsive-system-structure.md).

## 13. Entry

1. Manifest'in `entry` satırı bir screen adıdır ([02](02-package.md)).
2. Bu package'ın bir screen'ini adlandırır ve o screen'in required parameter'ı yoktur (D6106): app entry screen'i argument'sız açar.
3. Launch entry screen'i mount eder. Launch bir deep link taşıyorsa stack, entry screen ve üstünde eşleşen screen'den oluşur; eşleşen screen entry'nin kendisiyse sadece odur ([07](07-runtime.md)).
4. Bir library'nin screen'i ve entry'si yoktur ([02](02-package.md)).

## 14. Route'lar

1. `navigation.route` bir screen'in URL pattern'idir ve sadece screen root'ta olur (D3401).
2. Değer, interpolation içermeyen bir text literal'idir (D3404). `navigation.route` static bir leaf'tir; `structure.spread` girişi D2110'dur.
3. Pattern `/` ile başlar ve `/` ile ayrılan sıfır ya da daha çok segment'ten oluşur. Segment ya literal text'tir ya da `:name`'dir; `name`, screen'in bir parameter'ının `$`'sız adıdır (D3402). Tek başına `"*"` pattern'i, başka hiçbir route'un eşleşmediği link'leri yakalar.
4. Segment'lerin ve query parameter'larının doldurduğu parameter'ların type'ı `text`, `number`, `boolean` ya da bir symbol union'dır (D3402).
5. Query parameter'ları aynı adlı diğer parameter'ları doldurur. Değer parameter'ın type'ına parse edilir. Parse edilemeyen bir değer ya da bir required parameter'ı değersiz bırakan bir link o route ile eşleşmez.
6. Package'ta iki özdeş pattern ya da birden fazla `"*"` D3403'tür.
7. Route'lar arasındaki eşleşme sırası ve çalışırken gelen link'ler `navigation.deep-link` row'undadır ([schema/04](schema/04-state-logic-data.md)); stack'e etkisi [07](07-runtime.md)'dedir.

`pages/draft.dsn`:

```dsn id=03-15 file=pages/draft.dsn
page draft

thing draft
  navigation.route: "/drafts/:id"
  structure.screen: true
  structure.parameters: { $id: text }
  structure.example: { id: "d-1" }

  thing heading
    content.text.value: "Draft {$id}"
```

`/drafts/d-7` link'i `draft` screen'ini `$id` = `"d-7"` ile açar. `drafts` screen'indeki `navigate draft { id: $draft.id }` aynı screen'i record ile açar (§8.6).
