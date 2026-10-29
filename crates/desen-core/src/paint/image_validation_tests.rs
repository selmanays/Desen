use crate::base::archive::{Archive, Entry};
use crate::engine::{Engine, Reply};
use desen_frame::{Load, LoadFailure, Message, MessageBody};

fn load(images: &[(&str, &[u8])]) -> desen_frame::LoadResult {
    let mut entries = vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry {
            path: "pages/app.dsn".into(),
            bytes: b"page app\n\nthing app\n  structure.screen: true\n".to_vec(),
        },
    ];
    entries.extend(images.iter().map(|(path, bytes)| Entry { path: (*path).into(), bytes: bytes.to_vec() }));
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let Reply::Load(result) = Engine::new()
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("LOAD reply")
    };
    result
}
fn rejected(images: &[(&str, &[u8])], code: &str, path: &str) {
    let result = load(images);
    assert!(!result.ok, "malformed package images fail before launch");
    assert_eq!(result.reason, Some(LoadFailure::Check));
    assert_eq!(result.diagnostics.first().map(|d| d.code.as_str()), Some("R7401"));
    assert!(
        result.diagnostics.iter().any(|d| d.code == code && d.message.starts_with(&format!("{path}: "))),
        "{:#?}",
        result.diagnostics
    );
}
const MANIFEST: &str =
    "desen 1\n\npackage test/images\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";

#[test]
fn package_rejects_trns_gray_depth1_out_of_range() {
    rejected(
        &[(
            "assets/images/art.png",
            &[
                137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0,
                0, 0, 0, 55, 110, 249, 36, 0, 0, 0, 2, 116, 82, 78, 83, 0, 2, 152, 157, 172, 20, 0, 0, 0, 10,
                73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1, 72, 175, 164, 113, 0, 0, 0, 0, 73, 69,
                78, 68, 174, 66, 96, 130,
            ],
        )],
        "D6302",
        "assets/images/art.png",
    );
}

#[test]
fn package_rejects_trns_gray_depth2_out_of_range() {
    rejected(
        &[(
            "assets/images/art.png",
            &[
                137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 2, 0,
                0, 0, 0, 112, 206, 131, 244, 0, 0, 0, 2, 116, 82, 78, 83, 0, 4, 113, 254, 9, 33, 0, 0, 0, 10,
                73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1, 72, 175, 164, 113, 0, 0, 0, 0, 73, 69,
                78, 68, 174, 66, 96, 130,
            ],
        )],
        "D6302",
        "assets/images/art.png",
    );
}

#[test]
fn package_rejects_trns_gray_depth4_out_of_range() {
    rejected(
        &[(
            "assets/images/art.png",
            &[
                137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 4, 0,
                0, 0, 0, 255, 142, 118, 84, 0, 0, 0, 2, 116, 82, 78, 83, 0, 16, 107, 36, 221, 92, 0, 0, 0,
                10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1, 72, 175, 164, 113, 0, 0, 0, 0, 73,
                69, 78, 68, 174, 66, 96, 130,
            ],
        )],
        "D6302",
        "assets/images/art.png",
    );
}

#[test]
fn package_rejects_trns_gray_depth8_out_of_range() {
    rejected(
        &[(
            "assets/images/art.png",
            &[
                137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 0,
                0, 0, 0, 58, 126, 155, 85, 0, 0, 0, 2, 116, 82, 78, 83, 1, 0, 111, 136, 252, 121, 0, 0, 0,
                10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1, 72, 175, 164, 113, 0, 0, 0, 0, 73,
                69, 78, 68, 174, 66, 96, 130,
            ],
        )],
        "D6302",
        "assets/images/art.png",
    );
}

#[test]
fn package_rejects_trns_rgb8_out_of_range() {
    rejected(
        &[(
            "assets/images/art.png",
            &[
                137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2,
                0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 6, 116, 82, 78, 83, 0, 0, 1, 0, 0, 0, 214, 26, 96, 244,
                0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 96, 96, 96, 0, 0, 0, 4, 0, 1, 246, 23, 56, 85, 0,
                0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
            ],
        )],
        "D6302",
        "assets/images/art.png",
    );
}

#[test]
fn package_rejects_distance_singleton_length2() {
    rejected(
        &[(
            "assets/images/art.png",
            &[
                137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 3, 8, 0,
                0, 0, 0, 119, 182, 58, 94, 0, 0, 0, 81, 73, 68, 65, 84, 120, 1, 13, 192, 1, 8, 0, 0, 0, 64,
                160, 171, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170,
                170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170,
                170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170,
                170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 42, 24, 2, 0, 6, 0, 1, 21, 129, 160, 184,
                0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
            ],
        )],
        "D6302",
        "assets/images/art.png",
    );
}

#[test]
fn package_rejects_code_alphabet_singleton() {
    rejected(
        &[(
            "assets/images/art.png",
            &[
                137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 0,
                0, 0, 0, 58, 126, 155, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 1, 5, 0, 0, 4, 0, 0, 0, 1, 24,
                67, 150, 111, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
            ],
        )],
        "D6302",
        "assets/images/art.png",
    );
}

#[test]
fn package_rejects_side_limit() {
    rejected(
        &[(
            "assets/images/art.png",
            &[
                137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 64, 1, 0, 0, 0, 1, 8, 0,
                0, 0, 0, 236, 54, 130, 186, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1,
                72, 175, 164, 113, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
            ],
        )],
        "D6303",
        "assets/images/art.png",
    );
}

#[test]
fn package_rejects_area_limit() {
    rejected(
        &[(
            "assets/images/art.png",
            &[
                137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 64, 0, 0, 0, 16, 1, 8, 0,
                0, 0, 0, 100, 42, 117, 74, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1,
                72, 175, 164, 113, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
            ],
        )],
        "D6303",
        "assets/images/art.png",
    );
}

#[test]
fn package_rejects_jpeg_missing_eoi() {
    rejected(
        &[(
            "assets/images/art.jpg",
            &[
                255, 216, 255, 219, 0, 67, 0, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
                8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
                8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 255, 192, 0, 11, 8, 0, 8, 0, 8, 1, 1, 17, 0, 255, 196, 0,
                38, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 16, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 1, 0, 0, 63, 0, 63,
            ],
        )],
        "D6302",
        "assets/images/art.jpg",
    );
}

#[test]
fn package_rejects_density_size_mismatch() {
    rejected(
        &[
            (
                "assets/images/art.png",
                &[
                    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8,
                    0, 0, 0, 0, 58, 126, 155, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2,
                    0, 1, 72, 175, 164, 113, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
                ],
            ),
            (
                "assets/images/art@2x.png",
                &[
                    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 4, 8,
                    0, 0, 0, 0, 140, 154, 193, 162, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 96, 192, 4, 0,
                    0, 20, 0, 1, 125, 254, 30, 238, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
                ],
            ),
        ],
        "D6304",
        "assets/images/art@2x.png",
    );
}

#[test]
fn package_rejects_density_format_mismatch() {
    rejected(
        &[
            (
                "assets/images/art.png",
                &[
                    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8,
                    0, 0, 0, 0, 58, 126, 155, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2,
                    0, 1, 72, 175, 164, 113, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
                ],
            ),
            (
                "assets/images/art@2x.jpg",
                &[
                    255, 216, 255, 219, 0, 67, 0, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
                    8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
                    8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 255, 192, 0, 11, 8, 0, 2, 0, 2, 1, 1, 17, 0,
                    255, 196, 0, 38, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 16, 1, 0, 0, 0, 0,
                    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 1, 0, 0, 63, 0, 63, 255, 217,
                ],
            ),
        ],
        "D6304",
        "assets/images/art@2x.jpg",
    );
}
