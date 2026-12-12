//! Byte-rule reveal of a single retained RGBA surface. The rule opens each
//! texel up to its original opacity. RGB stays in its original color space.
use anyhow::{Result, ensure};

pub fn reveal_alpha(rgba: &[u8], rule: &[u8], phase: u16) -> Result<Vec<u8>> {
    ensure!(
        rule.len().checked_mul(4) == Some(rgba.len()),
        "rule and sprite extents differ"
    );
    let mut image = rgba.to_vec();
    for (pixel, &threshold) in image.chunks_exact_mut(4).zip(rule) {
        pixel[3] = u16::from(pixel[3]).min(phase.saturating_sub(u16::from(threshold))) as u8;
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_increasing_coverage_at_original_alpha_without_scaling_rgb() {
        let rgba = [13, 27, 39, 179, 2, 3, 4, 251];
        let mask = [0, 233];
        assert_eq!(
            reveal_alpha(&rgba, &mask, 100).unwrap(),
            [13, 27, 39, 100, 2, 3, 4, 0]
        );
        assert_eq!(
            reveal_alpha(&rgba, &mask, 255).unwrap(),
            [13, 27, 39, 179, 2, 3, 4, 22]
        );
        assert_eq!(reveal_alpha(&rgba, &mask, 512).unwrap(), rgba);
        assert!(reveal_alpha(&rgba, &[0], 100).is_err());
    }
}
