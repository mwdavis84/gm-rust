use super::*;
use image::{
    AnimationDecoder, ImageEncoder,
    codecs::{
        gif::{GifDecoder, GifEncoder},
        jpeg::JpegEncoder,
    },
};
fn mark(tool: Tool) -> Edit {
    Edit::Mark(Mark {
        tool,
        points: vec![(0.25, 0.25), (0.75, 0.75)],
        size: 5,
        aspect: None,
        label: "Hi & <test>".into(),
        sticker: Sticker::Crab,
        color: 0x00ff11,
    })
}
fn bytes(out: Output) -> Bytes {
    let Media::Encoded(_, data) = out.media else {
        panic!()
    };
    data
}
#[test]
fn normalize_exif_and_strip_private_data_unless_original_requested() {
    let mut data = Vec::new();
    let mut encoder = JpegEncoder::new(&mut data);
    let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0GPS-private";
    encoder.set_exif_metadata(exif.to_vec()).unwrap();
    let img = image::RgbImage::from_fn(32, 16, |x, _| {
        if x < 16 {
            image::Rgb([255, 0, 0])
        } else {
            image::Rgb([0, 0, 255])
        }
    });
    encoder.encode_image(&img).unwrap();
    let source: Bytes = data.into();
    assert!(source.windows(11).any(|b| b == b"GPS-private"));
    let original = render(&source, &[], true).unwrap();
    assert_eq!((original.width, original.height), (16, 32));
    assert_eq!(bytes(original), source);
    let clean = bytes(render(&source, &[], false).unwrap());
    assert!(!clean.windows(4).any(|b| b == b"Exif"));
    assert!(!clean.windows(11).any(|b| b == b"GPS-private"));
    let pixels = image::load_from_memory(&clean).unwrap().into_rgb8();
    assert_eq!(pixels.dimensions(), (16, 32));
    assert!(pixels[(8, 4)][0] > 240 && pixels[(8, 28)][2] > 240);
}
#[test]
fn redaction_is_flattened_and_opaque_after_reopening() {
    let original = RgbaImage::from_pixel(40, 24, Rgba([123, 45, 67, 99]));
    let source: Bytes = encode(original.clone(), false).unwrap().into();
    let data = bytes(render(&source, &[mark(Tool::Redact)], true).unwrap());
    let decoded = image::load_from_memory(&data).unwrap().into_rgba8();
    for (x, y, p) in decoded.enumerate_pixels() {
        assert_eq!(
            *p,
            if (10..30).contains(&x) && (6..18).contains(&y) {
                Rgba([0, 0, 0, 255])
            } else {
                original[(x, y)]
            }
        );
    }
    assert_eq!(bytes(render(&source, &[], true).unwrap()), source);
}
#[test]
fn crop_preset_and_annotations() {
    let img = RgbaImage::from_fn(160, 100, |x, y| {
        Rgba([(x % 2 * 255) as u8, y as u8, 125, 255])
    });
    let Edit::Mark(mut crop) = mark(Tool::Crop) else {
        unreachable!()
    };
    crop.aspect = Some(1.);
    let square = transform(img.clone(), &[Edit::Mark(crop)]).unwrap();
    assert_eq!(square.dimensions(), (50, 50));
    assert_eq!(square[(0, 0)], img[(40, 25)]);
    let rotated = transform(img.clone(), &[Edit::Rotate, Edit::Flip]).unwrap();
    assert_eq!(rotated[(4, 21)], img[(21, 4)]);
    assert_eq!(
        transform(rotated, &[Edit::Straighten(3), Edit::Resize(80)])
            .unwrap()
            .dimensions(),
        (50, 80)
    );
    for tool in [
        Tool::Pen,
        Tool::Highlight,
        Tool::Box,
        Tool::Arrow,
        Tool::Oval,
        Tool::Blur,
        Tool::Sticker,
    ] {
        assert!(
            transform(img.clone(), &[mark(tool)]).unwrap() != img,
            "{tool:?}"
        );
    }
}
#[test]
fn animations_keep_timing_and_redact_every_frame() {
    let mut data = Vec::new();
    let mut enc = GifEncoder::new(&mut data);
    for ms in [50, 120] {
        let pixels = RgbaImage::from_pixel(16, 12, Rgba([ms, 10, 20, 255]));
        enc.encode_frame(image::Frame::from_parts(
            pixels,
            0,
            0,
            image::Delay::from_numer_denom_ms(ms.into(), 1),
        ))
        .unwrap();
    }
    drop(enc);
    let result = render(&data.into(), &[mark(Tool::Redact)], false).unwrap();
    assert!(result.animated);
    let frames = GifDecoder::new(Cursor::new(bytes(result)))
        .unwrap()
        .into_frames()
        .collect_frames()
        .unwrap();
    assert_eq!(frames.len(), 2);
    for (frame, ms) in frames.iter().zip([50, 120]) {
        assert_eq!(frame.delay().numer_denom_ms(), (ms, 1));
        assert_eq!(frame.buffer()[(7, 6)], Rgba([0, 0, 0, 255]));
    }
}
#[cfg(windows)]
#[test]
fn windows_still_import_and_caption() {
    let img = native_decode(include_bytes!("../../assets/branding/app-icon-128.png")).unwrap();
    assert_eq!(img.dimensions(), (128, 128));
    assert!(transform(img.clone(), &[mark(Tool::Text)]).unwrap() != img);
    assert!(import(vec![0; 16], "heic").is_err());
    if let Some(path) = std::env::var_os("CRABME_HEIC_FIXTURE") {
        let data = import(std::fs::read(path).unwrap(), "heic").unwrap();
        assert!(image::load_from_memory(&data).is_ok());
    }
}
