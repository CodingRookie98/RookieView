// SPDX-License-Identifier: GPL-3.0-only

use std::io::Cursor;
use std::path::Path;

use rv_core::{DecodedImage, FormatKind, ImageDecoder, ImageError, ImageTransform};
use rv_image::{DefaultDecoder, transform_decoded, transform_rgba8, transform_rgba16f};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const YELLOW: [u8; 4] = [255, 255, 0, 255];

fn rgba(pixels: &[[u8; 4]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len() * 4);
    for pixel in pixels {
        out.extend_from_slice(pixel);
    }
    out
}

fn state(rotation_steps: u8, flip_horizontal: bool, flip_vertical: bool) -> ImageTransform {
    let mut transform = ImageTransform::new();
    if flip_horizontal {
        transform.flip_horizontal();
    }
    if flip_vertical {
        transform.flip_vertical();
    }
    for _ in 0..rotation_steps {
        transform.rotate_cw();
    }
    transform
}

mod transform_rgba8_tests {
    use super::*;

    struct CornerCase {
        name: &'static str,
        rotation_steps: u8,
        flip_horizontal: bool,
        flip_vertical: bool,
        expected: [[u8; 4]; 4],
    }

    #[test]
    fn eight_dihedral_states_map_corners_correctly() {
        let source = rgba(&[RED, GREEN, BLUE, YELLOW]);
        let cases = [
            CornerCase {
                name: "identity",
                rotation_steps: 0,
                flip_horizontal: false,
                flip_vertical: false,
                expected: [RED, GREEN, BLUE, YELLOW],
            },
            CornerCase {
                name: "R90",
                rotation_steps: 1,
                flip_horizontal: false,
                flip_vertical: false,
                expected: [BLUE, RED, YELLOW, GREEN],
            },
            CornerCase {
                name: "R180",
                rotation_steps: 2,
                flip_horizontal: false,
                flip_vertical: false,
                expected: [YELLOW, BLUE, GREEN, RED],
            },
            CornerCase {
                name: "R270",
                rotation_steps: 3,
                flip_horizontal: false,
                flip_vertical: false,
                expected: [GREEN, YELLOW, RED, BLUE],
            },
            CornerCase {
                name: "H",
                rotation_steps: 0,
                flip_horizontal: true,
                flip_vertical: false,
                expected: [GREEN, RED, YELLOW, BLUE],
            },
            CornerCase {
                name: "R90+H",
                rotation_steps: 1,
                flip_horizontal: true,
                flip_vertical: false,
                expected: [YELLOW, GREEN, BLUE, RED],
            },
            CornerCase {
                name: "V",
                rotation_steps: 0,
                flip_horizontal: false,
                flip_vertical: true,
                expected: [BLUE, YELLOW, RED, GREEN],
            },
            CornerCase {
                name: "R90+V",
                rotation_steps: 1,
                flip_horizontal: false,
                flip_vertical: true,
                expected: [RED, BLUE, GREEN, YELLOW],
            },
        ];

        let mut outputs = std::collections::HashSet::new();
        for case in cases {
            let transform = state(
                case.rotation_steps,
                case.flip_horizontal,
                case.flip_vertical,
            );
            let (width, height, pixels) =
                transform_rgba8(transform, 2, 2, &source).expect("valid 2x2 RGBA buffer");
            assert_eq!((width, height), (2, 2), "{}", case.name);
            assert_eq!(pixels, rgba(&case.expected), "{}", case.name);
            outputs.insert(pixels);
        }
        assert_eq!(outputs.len(), 8, "all eight D4 states must be distinct");
    }

    #[test]
    fn double_flip_plus_half_turn_acts_as_identity() {
        let source = rgba(&[RED, GREEN, BLUE, YELLOW]);
        let transform = state(2, true, true);
        assert!(transform.is_identity());
        let (width, height, pixels) =
            transform_rgba8(transform, 2, 2, &source).expect("valid 2x2 RGBA buffer");
        assert_eq!((width, height), (2, 2));
        assert_eq!(pixels, source);
    }

    #[test]
    fn non_square_90_and_270_rotations_swap_dimensions_and_map_pixels() {
        let source = rgba(&[
            [1, 0, 0, 255],
            [2, 0, 0, 255],
            [3, 0, 0, 255],
            [4, 0, 0, 255],
            [5, 0, 0, 255],
            [6, 0, 0, 255],
        ]);

        let mut rot90 = ImageTransform::new();
        rot90.rotate_cw();
        let (w90, h90, p90) = transform_rgba8(rot90, 3, 2, &source).expect("valid 3x2 RGBA buffer");
        assert_eq!((w90, h90), (2, 3));
        assert_eq!(
            p90,
            rgba(&[
                [4, 0, 0, 255],
                [1, 0, 0, 255],
                [5, 0, 0, 255],
                [2, 0, 0, 255],
                [6, 0, 0, 255],
                [3, 0, 0, 255],
            ])
        );

        let mut rot270 = ImageTransform::new();
        rot270.rotate_ccw();
        let (w270, h270, p270) =
            transform_rgba8(rot270, 3, 2, &source).expect("valid 3x2 RGBA buffer");
        assert_eq!((w270, h270), (2, 3));
        assert_eq!(
            p270,
            rgba(&[
                [3, 0, 0, 255],
                [6, 0, 0, 255],
                [2, 0, 0, 255],
                [5, 0, 0, 255],
                [1, 0, 0, 255],
                [4, 0, 0, 255],
            ])
        );

        let (w_back, h_back, p_back) =
            transform_rgba8(rot270, w90, h90, &p90).expect("valid 2x3 RGBA buffer");
        assert_eq!((w_back, h_back), (3, 2));
        assert_eq!(p_back, source);
    }

    #[test]
    fn invalid_buffer_length_returns_decode_error() {
        let transform = state(1, true, false);
        for bad in [&[0u8; 15][..], &[0u8; 17][..], &[][..]] {
            let err = transform_rgba8(transform, 2, 2, bad).expect_err("length mismatch must fail");
            assert!(
                matches!(err, ImageError::Decode(_)),
                "expected ImageError::Decode, got {err:?}"
            );
        }

        let err =
            transform_rgba8(transform, 0, 3, &[0u8; 1]).expect_err("0x3 with 1 byte must fail");
        assert!(
            matches!(err, ImageError::Decode(_)),
            "expected ImageError::Decode, got {err:?}"
        );

        let empty = transform_rgba8(transform, 0, 3, &[]).expect("0x3 empty image is valid");
        assert_eq!(empty, (3, 0, Vec::new()));
    }

    #[test]
    fn dimension_overflow_returns_too_large_error() {
        let transform = ImageTransform::new();
        let err = transform_rgba8(transform, u32::MAX, u32::MAX, &[])
            .expect_err("u32::MAX x u32::MAX must overflow");
        assert!(
            matches!(err, ImageError::TooLarge(_)),
            "expected ImageError::TooLarge, got {err:?}"
        );

        let err_half = transform_rgba8(transform, 1 << 31, 1 << 31, &[])
            .expect_err("2^31 x 2^31 x 4 must overflow u64/usize");
        assert!(
            matches!(err_half, ImageError::TooLarge(_)),
            "expected ImageError::TooLarge, got {err_half:?}"
        );
    }
}

mod transform_decoded_tests {
    use super::*;

    #[test]
    fn transform_decoded_updates_dimensions_pixels_and_preserves_format() {
        let image = DecodedImage::from_rgba8(
            3,
            2,
            rgba(&[
                [1, 0, 0, 255],
                [2, 0, 0, 255],
                [3, 0, 0, 255],
                [4, 0, 0, 255],
                [5, 0, 0, 255],
                [6, 0, 0, 255],
            ]),
            FormatKind::Png,
        );
        let mut transform = ImageTransform::new();
        transform.flip_horizontal().rotate_cw();

        let out =
            transform_decoded(&image, transform).expect("valid DecodedImage should transform");
        assert_eq!(out.width, 2);
        assert_eq!(out.height, 3);
        assert_eq!(out.format, FormatKind::Png);
        assert_eq!(
            out.as_rgba8().map(<[u8]>::to_vec),
            Some(rgba(&[
                [6, 0, 0, 255],
                [3, 0, 0, 255],
                [5, 0, 0, 255],
                [2, 0, 0, 255],
                [4, 0, 0, 255],
                [1, 0, 0, 255],
            ]))
        );
    }

    #[test]
    fn transform_decoded_returns_decode_error_on_corrupt_buffer_length() {
        let image = DecodedImage::from_rgba8(2, 2, vec![0u8; 4], FormatKind::Bmp);
        let err = transform_decoded(&image, ImageTransform::new())
            .expect_err("mismatched rgba8 length must fail");
        assert!(
            matches!(err, ImageError::Decode(_)),
            "expected ImageError::Decode, got {err:?}"
        );
    }

    #[test]
    fn transform_decoded_preserves_rgba16f_variant_color_info_and_words() {
        use rv_core::{ColorInfo, ColorPrimaries, HdrMetadata, TransferFunction};

        let color = ColorInfo {
            primaries: ColorPrimaries::DisplayP3,
            transfer: TransferFunction::Pq,
            is_hdr: true,
            hdr_metadata: Some(HdrMetadata {
                max_cll: Some(1000),
                ..HdrMetadata::default()
            }),
            icc_profile: None,
            icc_description: None,
            gain_map: None,
        };
        let words = vec![0x3c00, 0, 0, 0x3c00, 0x3800, 0, 0, 0x3c00];
        let image =
            DecodedImage::from_rgba16f(2, 1, words, FormatKind::Hdr).with_color(color.clone());
        let mut transform = ImageTransform::new();
        transform.rotate_cw();
        let out = transform_decoded(&image, transform).expect("rgba16f transforms");
        assert_eq!((out.width, out.height), (1, 2));
        assert_eq!(out.format, FormatKind::Hdr);
        assert_eq!(out.color, color);
        assert_eq!(out.byte_len(), 16);
        assert!(out.as_rgba8().is_none());
        assert_eq!(
            out.as_rgba16f(),
            Some([0x3c00, 0, 0, 0x3c00, 0x3800, 0, 0, 0x3c00].as_slice())
        );
        let (w, h, rotated) = transform_rgba16f(transform, 1, 2, out.as_rgba16f().unwrap_or(&[]))
            .expect("2x3 rgba16f transforms back");
        assert_eq!((w, h), (2, 1));
        assert_eq!(rotated, vec![0x3800, 0, 0, 0x3c00, 0x3c00, 0, 0, 0x3c00]);
    }
}

mod default_decoder_tests {
    use super::*;

    #[test]
    fn default_decoder_implements_object_safe_port_and_roundtrips_bytes() {
        let decoder_instance = DefaultDecoder;
        let decoder: &dyn ImageDecoder = &decoder_instance;

        let im = image::RgbaImage::from_pixel(2, 1, image::Rgba([10, 20, 30, 255]));
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(im)
            .write_to(&mut buf, image::ImageFormat::Png)
            .expect("encode test PNG");

        let decoded = decoder
            .decode_bytes(buf.get_ref(), Some(FormatKind::Png))
            .expect("decode PNG with declared format");
        assert_eq!((decoded.width, decoded.height), (2, 1));
        assert_eq!(decoded.format, FormatKind::Png);
        assert_eq!(
            decoded.as_rgba8().map(|pixels| &pixels[..4]),
            Some(&[10, 20, 30, 255][..])
        );

        let sniffed = decoder
            .decode_bytes(buf.get_ref(), None)
            .expect("decode PNG with sniffed format");
        assert_eq!(sniffed.format, FormatKind::Png);

        let missing = decoder
            .decode_path(Path::new("nonexistent_r3_image_test_file.png"))
            .expect_err("missing path must fail");
        assert!(
            matches!(missing, ImageError::Io(_)),
            "expected ImageError::Io, got {missing:?}"
        );
    }
}
