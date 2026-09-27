# Bundled fonts

The engine's `sans` and `mono` families (BUNDLED_FONTS, spec 07 §17). The
files are byte-for-byte copies of local files; nothing was downloaded or
modified. `crates/desen-core/src/text/bundled.rs` embeds them with
`include_bytes!`.

| File | Source | SHA-256 |
|---|---|---|
| `google-sans.ttf` | `~/Library/Fonts/GoogleSans-VariableFont_GRAD,opsz,wght.ttf` | `d3224ef61c2411ce6d2eb2b1caca78e4bd48f7371b01b73d246bb2373033fba9` |
| `google-sans-italic.ttf` | `~/Library/Fonts/GoogleSans-Italic-VariableFont_GRAD,opsz,wght.ttf` | `a1db7d526878b2d75d3aa4f3f387039ea8102d534de26261282c4efcaf93547a` |
| `liberation-mono.ttf` | `makepad-widgets-1.0.0/resources/LiberationMono-Regular.ttf` from the local cargo registry | `3e396ddd3d1c7d3dca1fb16dd64802b32f295f856ac10c0c1f2ab1c738196045` |

## Google Sans (`sans`)

- Version: `Version 12.001;[9b76f496a]` (name ID 5).
- Variable axes: `opsz` 17–18 (default 18), `wght` 400–700 (default 400),
  `GRAD` −50–200 (default 0). Named instances: Regular 400, Medium 500,
  Bold 700 (and the Italic, Medium Italic, Bold Italic counterparts).
- The engine instances `wght` 400, 500, 600 and 700 of each file; `opsz` and
  `GRAD` stay at their defaults.
- License: SIL Open Font License, Version 1.1.
- Name table strings:
  - Copyright (ID 0): "Copyright 2025 The Google Sans Project Authors
    (github.com/googlefonts/googlesans)"
  - Trademark (ID 7): "“Google” and “Google Sans” are trademarks of Google
    LLC."
  - License (ID 13): "This Font Software is licensed under the SIL Open Font
    License, Version 1.1. This license is available with a FAQ at:
    https://openfontlicense.org"
  - License URL (ID 14): "https://openfontlicense.org"

## Liberation Mono (`mono`)

- Version: `Version 1.04` (name ID 5), Regular only.
- License: the Liberation 1.x font license (Red Hat's license for Liberation
  fonts before 2.0: GNU GPL version 2 with a font exception and additional
  terms), not the SIL OFL that covers Liberation 2.x.
- Name table strings:
  - Copyright (ID 0): "Digitized data © 2007 Ascender Corporation. All rights
    reserved."
  - Trademark (ID 7): "Liberation is a trademark of Red Hat, Inc. registered
    in U.S. Patent and Trademark Office and certain other jurisdictions."
  - License (ID 13): "Use of this Liberation font software is subject to the
    license agreement under which you accepted the Liberation font software."
  - License URL (ID 14): "http://www.ascendercorp.com/liberation.html"

## Missing, needs the user's approval to download

- The full text of the SIL Open Font License 1.1 (`OFL.txt`), which must
  accompany Google Sans when it is redistributed.
- The full text of the Liberation 1.x license.
- `mono` 700: no Liberation Mono Bold is available locally. Until it is
  added, TX2 resolves `mono` 700 to 400.
- `emoji`: no `COLR` version 0 emoji face is bundled.

## Coverage against BUNDLED_FONTS

Spec 07 §17 lists the blocks `sans` and `mono` cover. The files cover them
only partly (assigned, non-control code points mapped by `cmap`, Unicode
16.0.0):

| Block | `sans` (both files) | `mono` |
|---|---|---|
| Basic Latin | 95/95 | 95/95 |
| Latin-1 Supplement | 95/95 | 95/95 |
| Latin Extended-A | 126/128 | 128/128 |
| Latin Extended-B | 27/208 | 11/208 |
| Latin Extended Additional | 101/256 | 8/256 |
| Greek and Coptic | 78/135 | 73/135 |
| Cyrillic | 220/256 | 94/256 |
| General Punctuation | 42/86 | 26/86 |
| Currency Symbols | 15/33 | 4/33 |
| Letterlike Symbols | 11/80 | 6/80 |
| Number Forms | 25/60 | 4/60 |
| Arrows | 9/112 | 7/112 |
| Box Drawing | — | 40/128 |
| Block Elements | — | 8/32 |

## Size

The two Google Sans files are 4.8 MB and 5.1 MB; most of it is `gvar`,
`GPOS` and `glyf` for scripts beyond BUNDLED_FONTS (Devanagari, Bengali,
Thai and others). Subsetting them to the BUNDLED_FONTS blocks would shrink
the engine, but needs a subsetter this repository does not have yet.
