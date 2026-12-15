use super::{Bitmap, MAX_EDGE, MAX_IMAGE_FILE};
use webpkit::{DecodeOptions, PixelLayout};

fn number(data: &[u8]) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?) as usize)
}

pub(super) fn inspect(data: &[u8]) -> Option<((usize, usize), bool)> {
    let mut lossy = false;
    if data.len() > MAX_IMAGE_FILE
        || data.get(..4)? != b"RIFF"
        || data.get(8..12)? != b"WEBP"
        || number(data.get(4..)?)? != data.len() - 8
    {
        return None;
    }
    let mut chunks = &data[12..];
    let mut image = None;
    let mut canvas = None;
    for n in 0..64 {
        if chunks.is_empty() {
            break;
        }
        let kind = chunks.get(..4)?;
        let size = number(chunks.get(4..)?)?;
        let body = chunks.get(8..)?;
        let payload = body.get(..size)?;
        chunks = body.get(size.checked_add(size & 1)?..)?;
        match kind {
            b"VP8X" => {
                if n != 0 || size != 10 || payload[0] & 2 != 0 {
                    return None;
                }
                let axis = |b: &[u8]| {
                    1 + usize::from(b[0]) + (usize::from(b[1]) << 8) + (usize::from(b[2]) << 16)
                };
                canvas = Some((axis(&payload[4..7]), axis(&payload[7..10])));
            }
            b"VP8L" => {
                if image.is_some() || *payload.first()? != 0x2f {
                    return None;
                }
                let bits = number(payload.get(1..)?)?;
                image = Some((1 + (bits & 0x3fff), 1 + ((bits >> 14) & 0x3fff)));
            }
            b"VP8 " => {
                lossy = true;
                if image.is_some()
                    || size < 10
                    || payload[0] & 1 != 0
                    || payload[3..6] != [0x9d, 1, 0x2a]
                {
                    return None;
                }
                let bits = number(&payload[6..10])?;
                image = Some((bits & 0x3fff, (bits >> 16) & 0x3fff));
            }
            b"ANIM" | b"ANMF" => return None,
            _ => {}
        }
    }
    let (width, height) = image?;
    if !chunks.is_empty()
        || canvas.is_some_and(|c| Some(c) != image)
        || !(1..=MAX_EDGE).contains(&width)
        || !(1..=MAX_EDGE).contains(&height)
    {
        return None;
    }
    Some(((width, height), lossy))
}

fn large_lossy(
    data: &[u8],
    (width, height): (usize, usize),
    opts: &DecodeOptions,
) -> Option<webpkit::Image> {
    use webpkit::{
        alpha::{parse_header, unfilter, AlphaCompression},
        container::reader::{read_container, ImageChunk},
    };
    let file = read_container(data, false).ok()?;
    if file.animated {
        return None;
    }
    let ImageChunk::Lossy(payload) = file.image? else {
        return None;
    };
    let alpha = if let Some(source) = file.alpha {
        let (header, bytes) = parse_header(source).ok()?;
        let mut plane = match header.compression {
            AlphaCompression::None => bytes.get(..width * height)?.to_vec(),
            AlphaCompression::Lossless => {
                let expanded =
                    webpkit::lossless::decode_alpha_with(bytes, width as u32, height as u32, opts)
                        .ok()?;
                let mut compact = alloc::vec::Vec::new();
                compact.try_reserve_exact(width * height).ok()?;
                compact.extend_from_slice(&expanded);
                compact
            }
        };
        if plane.len() != width * height {
            return None;
        }
        unfilter(header.filter, &mut plane, width, height);
        Some(plane)
    } else {
        None
    };
    let mut image = webpkit::lossy::decode_with(payload, opts).ok()?;
    if let Some(plane) = alpha {
        image.apply_alpha_plane(&plane).ok()?
    }
    Some(image)
}

pub(super) fn read(
    data: &[u8],
    (width, height): (usize, usize),
    split_alpha: bool,
) -> Option<Bitmap> {
    let opts = DecodeOptions::new()
        .layout(PixelLayout::Rgba8)
        .max_pixels((width * height) as u64)
        .read_metadata(false);
    let image = if split_alpha {
        large_lossy(data, (width, height), &opts)?
    } else {
        webpkit::decode_with(data, &opts).ok()?
    };
    if (image.width() as usize, image.height() as usize) != (width, height) {
        return None;
    }
    let samples = image.into_pixels();
    if samples.len() != width * height * 4 {
        return None;
    }
    Some(Bitmap {
        width,
        height,
        channels: 4,
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use webpkit::{Dimensions, Encoder, Image, Metadata};

    fn decode(data: &[u8]) -> Option<Bitmap> {
        let (size, _) = inspect(data)?;
        read(data, size, false)
    }

    fn sample() -> Image {
        Image::from_parts(
            Dimensions::new(4, 4).unwrap(),
            PixelLayout::Rgba8,
            [0x21, 0x90, 0xe1, 0x80].repeat(16),
            true,
            Metadata::default(),
        )
    }

    #[test]
    fn bounded_lossless_and_lossy_stills_preserve_alpha() {
        let src = sample();
        let data = Encoder::lossless().encode(&src).unwrap();
        let decoded = decode(&data).unwrap();
        assert_eq!(decoded.samples, [0x21, 0x90, 0xe1, 0x80].repeat(16));
        let lossy = Encoder::lossy().encode(&src).unwrap();
        let photo = decode(&lossy).unwrap();
        let split = read(&lossy, (4, 4), true).unwrap();
        assert_eq!(split.samples, photo.samples);
        assert_eq!((photo.width, photo.height, photo.channels), (4, 4, 4));
        assert!(photo.samples.chunks_exact(4).all(|p| p[3] == 0x80));
        for n in 0..data.len() {
            assert!(decode(&data[..n]).is_none());
        }
    }

    #[test]
    fn rejects_animation_and_large_headers_before_allocating_pixels() {
        let mut bytes = *b"RIFF\x12\0\0\0WEBPVP8L\x05\0\0\0\x2f\0\0\0\0\0";
        assert_eq!(inspect(&bytes), Some(((1, 1), false)));
        bytes[21..25].copy_from_slice(&0xfffu32.to_le_bytes());
        assert_eq!(inspect(&bytes), None);
        bytes[21..25].copy_from_slice(&(1023u32 | (1023 << 14)).to_le_bytes());
        assert_eq!(inspect(&bytes), Some(((1024, 1024), false)));
        let mut movie = Encoder::lossy().encode(&sample()).unwrap();
        assert_eq!(&movie[12..16], b"VP8X");
        movie[20] |= 2;
        assert!(inspect(&movie).is_none());
        let mut corrupt = Encoder::lossless().encode(&sample()).unwrap();
        corrupt[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&corrupt).is_none());
    }
}
