# Bundled fonts

Engine0.8.0 carries immutable `sans`, `mono` and `emoji` families (07 section17,
schema02 TX1–TX4). All font bytes are unmodified. [sources.json](sources.json)
records every font/license hash and upstream. No platform font lookup, system
installation, subsetting or synthetic bold is used.

Google Sans12.001 remains primary Sans at real400/500/600/700 upright/italic
instances; `opsz`18, `GRAD`0 and existing glyph geometry remain unchanged.
Liberation Mono1.04 remains primary Mono400. Noto Sans Mono2.014 supplies real
Mono700 and complementary Mono400 coverage. Ordered Noto Sans2.015,
Symbols2.003, Symbols2 2.008, Coptic2.004 and Math3.000 sources complete the
specified blocks. Every physical source uses its real TX2 weights and TX3
italic or12-degree oblique. A final upright Noto Sans source covers characters
absent from its real italic files. No scalar, name, role or script special case
chooses a font. All requested-family candidates precede Sans, then Emoji;
processing errors report R7215 instead of trying another font.

OpenMoji16.0.0 supplies the single COLRv0/CPAL0 Emoji face. Credit: OpenMoji
contributors and HfG Schwäbisch Gmünd, https://openmoji.org/ . The unmodified
font/artwork are CC BY-SA4.0: https://creativecommons.org/licenses/by-sa/4.0/ .
The full [upstream license](LICENSE.OpenMoji.txt) accompanies this source;
https://github.com/hfg-gmuend/openmoji/tree/16.0.0 is the pinned upstream.
No endorsement is implied. Twemoji0.7.0 is retired from the new engine, with
its old bytes, source and proof programs preserved in verified A6 evidence.

## Native contracts

The actual native pipeline checks1544 assigned non-control common-block
characters and1704 Mono characters at every required weight/style; real Mono
bold outlines; and all3781 fully-qualified RGI sequences in the exact official
Unicode16 corpus. Every emoji has one actual nonempty color drawing and no
extra visible component or spacing.206 OpenMoji sequences retain an empty,
zero-width FE0F buffer record. Native/direct face/glyph identities and actual
advances must agree. Controls, formats, surrogates, private-use and unassigned
categories are excluded; arbitrary missing glyphs are not.

The common blocks are Basic Latin, Latin1 Supplement, Latin ExtendedA/B,
Latin Extended Additional, Greek and Coptic, Cyrillic, General Punctuation,
Currency Symbols, Letterlike Symbols, Number Forms and Arrows. Mono adds
Box Drawing and Block Elements. Other scripts remain package-supplied;
this is not an all-Unicode font coverage claim.

## Redistribution

The generated `THIRD-PARTY-NOTICES.txt` carries attribution/source links and
the full Google/Noto OFL1.1, Liberation1.x GPLv2+font-exception/additional
terms and OpenMoji CC BY-SA4.0. Google Sans's copyright/trademark belongs to
the Google Sans authors/Google LLC. Liberation1.04's original copyright is
Digitized data ©2007 Ascender Corporation; Liberation is a Red Hat trademark.
The old font is not relicensed under Liberation2.x's OFL. Original name,
copyright and license tables are preserved. `python3 -B tools/font_notices.py
--check` verifies exact generated native/source/browser copies.

## Actual byte inventory

| File | Bytes | SHA256 |
| --- | ---: | --- |
| `NotoSans-Bold.ttf` | 838072 | `3a08a47daa00cade516425c15c57615aef2fd418ec9811a7b9f465088f92cc05` |
| `NotoSans-BoldItalic.ttf` | 853344 | `2e34b41a4b9c234b1be7dff6d06cba18811ecb694b41350873edf0ec16a0f0fa` |
| `NotoSans-Italic.ttf` | 845312 | `126522ae1bb9cd92120287fc47dfc74ef981e73931d93e52c565fb7e09b2d74a` |
| `NotoSans-Medium.ttf` | 824408 | `1d1570dd66d70cbcd56646c55580c3cc453c7abc505534230c165f93b55ad394` |
| `NotoSans-MediumItalic.ttf` | 838056 | `b49c370b3809895db3d35e235c1f4d521dc85605b2aacfccb3c62a81290886e9` |
| `NotoSans-Regular.ttf` | 825628 | `f5f552c8c5edb61fe6efb824baf4d4de47b1a8689ab4925ff43f7bd6a4ebece5` |
| `NotoSans-SemiBold.ttf` | 830444 | `bfcab863fec70318e9af8ead5266176a5231a77e693dacfc10f572754f9463a6` |
| `NotoSans-SemiBoldItalic.ttf` | 843368 | `b06c11c6808966131714624ec2aaf5767b596fd6c4b709245cdab391aaf96d8f` |
| `NotoSansCoptic-Regular.ttf` | 31368 | `37712bf2c7e2d0b9597769663a7b7db97a7845a34ae1bff85d8285a45a4771c0` |
| `NotoSansMath-Regular.ttf` | 657440 | `b127e84699212b6b2ef50aff58e0ebebeec04ffe6db1b9eb9e209c8c3d97b4aa` |
| `NotoSansMono-Bold.ttf` | 387484 | `1100772b2f79c102402a1011df5e2226517d0f40ac553a25fb12fdbad8c11b85` |
| `NotoSansMono-Regular.ttf` | 388660 | `87f8ce0522a6c99b743ee5fc75b4073cfdd575639119672828b7b9944b65b4f4` |
| `NotoSansSymbols-Bold.ttf` | 146136 | `e1e81b03028777dcf556dc22c18cb34c8e8cecdca66a494d7a0dae02f7f491df` |
| `NotoSansSymbols-Medium.ttf` | 145512 | `89cdcb8f8d1d478a204a0fff1d9570768ecfc6256eac98088f178830d693dc19` |
| `NotoSansSymbols-Regular.ttf` | 145508 | `6eea9cb4cd39269ea9f95ba5c2735f80ae74049dfc9e1a7c932a5cfc8f0c3030` |
| `NotoSansSymbols-SemiBold.ttf` | 146220 | `ba7f7e3902f55ea4832c29984e08766b26e2883ff4ef6ef92c55ecac1dad33dc` |
| `NotoSansSymbols2-Regular.ttf` | 671568 | `c4a0a80f0041ce4be81e2478faad22776d23edb98ae3f0d19bd37044820ecf9d` |
| `OpenMoji-color-glyf_colr_0.ttf` | 2588304 | `34ecd53936abe2df5e0773ec4dc402ad627e3157e503c382940d82a942e40a8e` |
| `google-sans-italic.ttf` | 5143776 | `a1db7d526878b2d75d3aa4f3f387039ea8102d534de26261282c4efcaf93547a` |
| `google-sans.ttf` | 4845504 | `d3224ef61c2411ce6d2eb2b1caca78e4bd48f7371b01b73d246bb2373033fba9` |
| `liberation-mono.ttf` | 108168 | `3e396ddd3d1c7d3dca1fb16dd64802b32f295f856ac10c0c1f2ab1c738196045` |
