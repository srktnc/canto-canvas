//! In-place conversion of decoded straight RGBA to premultiplied pixels.
type Pixel = [u8; 4];

pub(super) fn scalar(pixels: &mut [Pixel]) {
    for [r, g, b, a] in pixels {
        for c in [r, g, b] {
            *c = ((u16::from(*c) * u16::from(*a) + 127) / 255) as u8;
        }
    }
}

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
pub(super) fn convert(pixels: &mut [Pixel]) {
    use std::arch::aarch64::*;
    let (groups, tail) = pixels.as_chunks_mut::<8>();
    for group in groups {
        let ptr = group.as_mut_ptr().cast::<u8>();
        // SAFETY: NEON is enabled at compile time. Both operations touch exactly
        // 32 bytes in this exclusively borrowed group of eight packed pixels.
        unsafe {
            let mut rgba = vld4_u8(ptr);
            let a = rgba.3;
            let channel = |c| {
                // Rounded divide by 255. The largest intermediate is 65407.
                let x = vmlal_u8(vdupq_n_u16(128), c, a);
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(x, x))
            };
            rgba.0 = channel(rgba.0);
            rgba.1 = channel(rgba.1);
            rgba.2 = channel(rgba.2);
            vst4_u8(ptr, rgba);
        }
    }
    scalar(tail);
}
#[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
pub(super) use scalar as convert;

pub(super) fn apply(pixels: &mut [Pixel]) {
    // Image decode may already be on a worker. Bound fan-out and keep the
    // common case (icons, thumbnails, small frames) entirely allocation-free.
    #[cfg(not(target_arch = "wasm32"))]
    if pixels.len() >= 4 * 1024 * 1024 {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        if threads > 1 {
            let span = pixels.len().div_ceil(threads);
            std::thread::scope(|scope| {
                let (first, others) = pixels.split_at_mut(span);
                for chunk in others.chunks_mut(span) {
                    scope.spawn(|| convert(chunk));
                }
                convert(first);
            });
            return;
        }
    }
    convert(pixels);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_scalar_for_all_channel_alpha_pairs_and_partial_blocks() {
        let mut pixels: Vec<_> = (0..=255u8)
            .flat_map(|a| (0..=255u8).map(move |c| [c, 255 - c, c.rotate_left(1), a]))
            .collect();
        pixels.extend_from_within(123..130);
        let mut expected = pixels.clone();
        scalar(&mut expected);
        apply(&mut pixels);
        assert_eq!(pixels, expected);
    }

    #[test]
    fn large_image_splits_preserve_the_last_pixel() {
        let mut pixels = vec![[255, 128, 0, 64]; 4 * 1024 * 1024 + 3];
        apply(&mut pixels);
        assert!(pixels.iter().all(|p| *p == [64, 32, 0, 64]));
    }
}
