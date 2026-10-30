use super::*;

fn scalar_over(destination: &mut [u8], source: Px, coverage: u8) {
    if coverage == 0 || source[3] == 0 {
        return;
    }
    // Integer division spells the scalar source-over formula independently
    // of the renderer's div255 helper and span implementation.
    let scaled = source.map(|channel| (u32::from(channel) * u32::from(coverage) + 127) / 255);
    let inverse = 255 - scaled[3];
    for (destination, source) in destination.iter_mut().zip(scaled) {
        *destination = (source + (u32::from(*destination) * inverse + 127) / 255) as u8;
    }
}

#[test]
fn constant_solid_spans_keep_all_alpha_coverage_pairs_without_repeated_source_scaling() {
    let initial: Vec<u8> =
        [0u8, 1, 63, 127, 254, 255].into_iter().flat_map(|alpha| [0, alpha / 3, alpha, alpha]).collect();
    let mut expected = initial.clone();
    let mut actual = initial.clone();
    let mut colors = Vec::new();
    for alpha in 0..=255u8 {
        for coverage in 0..=255u8 {
            for channel in [0, alpha / 2, alpha] {
                let source = [channel, alpha - channel, alpha / 3, alpha];
                expected.copy_from_slice(&initial);
                actual.copy_from_slice(&initial);
                for destination in expected.chunks_exact_mut(4) {
                    scalar_over(destination, source, coverage);
                }
                paint_row(
                    &mut Surface {
                        data: &mut actual,
                        rect: PixelRect::new(0, 0, 6, 1),
                        opaque: None,
                        excess: None,
                    },
                    0,
                    0,
                    6,
                    &[coverage; 6],
                    &Shader::Solid(source),
                    &mut colors,
                );
                assert_eq!(actual, expected, "alpha {alpha}, coverage {coverage}, channel {channel}");
            }
        }
    }
    source_scalings_follow_spans();
}

fn source_scalings_follow_spans() {
    let bounds = PixelRect::new(-4, 3, 84, 4);
    let source = [77, 43, 12, 128];
    let mut coverage = vec![0; 88];
    coverage[2..24].fill(1);
    coverage[24..55].fill(128);
    coverage[55..85].fill(255);
    let initial: Vec<u8> = (0..88u8).flat_map(|alpha| [alpha / 2, alpha / 3, alpha, alpha]).collect();
    let mut expected = initial.clone();
    for (destination, coverage) in expected.chunks_exact_mut(4).zip(&coverage) {
        scalar_over(destination, source, *coverage);
    }
    let mut actual = initial;
    SOURCE_COVERAGE_SCALINGS.with(|count| count.set(0));
    paint_row(
        &mut Surface { data: &mut actual, rect: bounds, opaque: None, excess: None },
        3,
        -4,
        84,
        &coverage,
        &Shader::Solid(source),
        &mut Vec::new(),
    );
    let scalings = SOURCE_COVERAGE_SCALINGS.with(std::cell::Cell::get);
    assert_eq!(actual, expected, "all source-over pixels agree before measuring work");
    assert_eq!(scalings, 3, "each nonzero constant span scales its source once");
}
