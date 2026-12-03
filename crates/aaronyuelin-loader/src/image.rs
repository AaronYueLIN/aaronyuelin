//! PNG decode and quality-preserving downscale.
//!
//! Base-color maps are filtered in linear light and written back as sRGB.
//! Normal maps are averaged as unit vectors and re-normalized. Roughness and
//! other data maps are box-filtered in their stored encoding.

use std::io::Cursor;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SampleSpace {
    Srgb,
    Linear,
    Normal,
}

pub fn png_ihdr_size(data: &[u8]) -> Result<(u32, u32), String> {
    const SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
    if data.len() < 24 || &data[..8] != SIG {
        return Err("image is not a PNG".into());
    }
    if &data[12..16] != b"IHDR" {
        return Err("PNG is missing IHDR".into());
    }
    let width = u32::from_be_bytes(data[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(data[20..24].try_into().unwrap());
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return Err(format!("PNG size {width}x{height} is not usable"));
    }
    Ok((width, height))
}

pub fn decode_png_rgba(data: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|err| err.to_string())?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buf).map_err(|err| err.to_string())?;
    let width = frame.width;
    let height = frame.height;
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return Err(format!("PNG size {width}x{height} is not usable"));
    }
    let pixels = &buf[..frame.buffer_size()];
    let rgba = to_rgba(pixels, width, height, frame.color_type)?;
    Ok((width, height, rgba))
}

fn to_rgba(pixels: &[u8], width: u32, height: u32, color: png::ColorType) -> Result<Vec<u8>, String> {
    let count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| "PNG dimensions overflow".to_string())?;
    match color {
        png::ColorType::Rgba => {
            if pixels.len() < count * 4 {
                return Err("PNG RGBA buffer is short".into());
            }
            Ok(pixels[..count * 4].to_vec())
        }
        png::ColorType::Rgb => {
            if pixels.len() < count * 3 {
                return Err("PNG RGB buffer is short".into());
            }
            let mut rgba = Vec::with_capacity(count * 4);
            for px in pixels[..count * 3].chunks_exact(3) {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            Ok(rgba)
        }
        png::ColorType::Grayscale => {
            if pixels.len() < count {
                return Err("PNG gray buffer is short".into());
            }
            let mut rgba = Vec::with_capacity(count * 4);
            for &y in &pixels[..count] {
                rgba.extend_from_slice(&[y, y, y, 255]);
            }
            Ok(rgba)
        }
        png::ColorType::GrayscaleAlpha => {
            if pixels.len() < count * 2 {
                return Err("PNG gray-alpha buffer is short".into());
            }
            let mut rgba = Vec::with_capacity(count * 4);
            for px in pixels[..count * 2].chunks_exact(2) {
                rgba.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            Ok(rgba)
        }
        other => Err(format!("unsupported PNG color type {other:?}")),
    }
}

pub fn fit_side(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max_side || max_side == 0 {
        return (width, height);
    }
    let scale = max_side as f64 / longest as f64;
    let dw = ((width as f64 * scale).round() as u32).clamp(1, max_side);
    let dh = ((height as f64 * scale).round() as u32).clamp(1, max_side);
    (dw, dh)
}

pub fn resize_rgba(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32, space: SampleSpace) -> Result<Vec<u8>, String> {
    let need = (sw as usize)
        .checked_mul(sh as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "texture dimensions overflow".to_string())?;
    if src.len() < need {
        return Err("texture pixel buffer is short".into());
    }
    if sw == dw && sh == dh {
        return Ok(src[..need].to_vec());
    }
    let mut dst = vec![0u8; (dw as usize) * (dh as usize) * 4];
    for y in 0..dh {
        let y0 = (y as u64 * sh as u64) / dh as u64;
        let y1 = (((y as u64 + 1) * sh as u64) / dh as u64).max(y0 + 1).min(sh as u64);
        for x in 0..dw {
            let x0 = (x as u64 * sw as u64) / dw as u64;
            let x1 = (((x as u64 + 1) * sw as u64) / dw as u64).max(x0 + 1).min(sw as u64);
            let mut acc = [0f32; 4];
            let mut n = 0f32;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = ((sy as u32 * sw + sx as u32) as usize) * 4;
                    match space {
                        SampleSpace::Srgb => {
                            acc[0] += srgb_to_linear(src[i]);
                            acc[1] += srgb_to_linear(src[i + 1]);
                            acc[2] += srgb_to_linear(src[i + 2]);
                            acc[3] += src[i + 3] as f32 / 255.0;
                        }
                        SampleSpace::Linear => {
                            acc[0] += src[i] as f32;
                            acc[1] += src[i + 1] as f32;
                            acc[2] += src[i + 2] as f32;
                            acc[3] += src[i + 3] as f32;
                        }
                        SampleSpace::Normal => {
                            acc[0] += src[i] as f32 / 255.0 * 2.0 - 1.0;
                            acc[1] += src[i + 1] as f32 / 255.0 * 2.0 - 1.0;
                            acc[2] += src[i + 2] as f32 / 255.0 * 2.0 - 1.0;
                            acc[3] += src[i + 3] as f32 / 255.0;
                        }
                    }
                    n += 1.0;
                }
            }
            let o = ((y * dw + x) as usize) * 4;
            let inv = 1.0 / n;
            match space {
                SampleSpace::Srgb => {
                    dst[o] = linear_to_srgb(acc[0] * inv);
                    dst[o + 1] = linear_to_srgb(acc[1] * inv);
                    dst[o + 2] = linear_to_srgb(acc[2] * inv);
                    dst[o + 3] = byte_from_unit(acc[3] * inv);
                }
                SampleSpace::Linear => {
                    dst[o] = byte_from_byte(acc[0] * inv);
                    dst[o + 1] = byte_from_byte(acc[1] * inv);
                    dst[o + 2] = byte_from_byte(acc[2] * inv);
                    dst[o + 3] = byte_from_byte(acc[3] * inv);
                }
                SampleSpace::Normal => {
                    let mut nx = acc[0] * inv;
                    let mut ny = acc[1] * inv;
                    let mut nz = acc[2] * inv;
                    let len = (nx * nx + ny * ny + nz * nz).sqrt();
                    if len > 1e-8 {
                        nx /= len;
                        ny /= len;
                        nz /= len;
                    } else {
                        nx = 0.0;
                        ny = 0.0;
                        nz = 1.0;
                    }
                    dst[o] = byte_from_unit(nx * 0.5 + 0.5);
                    dst[o + 1] = byte_from_unit(ny * 0.5 + 0.5);
                    dst[o + 2] = byte_from_unit(nz * 0.5 + 0.5);
                    dst[o + 3] = byte_from_unit(acc[3] * inv);
                }
            }
        }
    }
    Ok(dst)
}

fn srgb_to_linear(u: u8) -> f32 {
    let c = u as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let encoded = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    byte_from_unit(encoded)
}

fn byte_from_unit(c: f32) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn byte_from_byte(c: f32) -> u8 {
    c.clamp(0.0, 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_box_is_not_a_gamma_average() {
        // Two black and two white texels. A gamma average is ~128.
        // Linear-light 0.5 encodes to about 188.
        let src = [
            0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255,
        ];
        let dst = resize_rgba(&src, 2, 2, 1, 1, SampleSpace::Srgb).unwrap();
        assert!(dst[0] > 170 && dst[0] < 200, "sRGB byte {}", dst[0]);
        assert_eq!(dst[0], dst[1]);
        assert_eq!(dst[1], dst[2]);
        assert_eq!(dst[3], 255);
    }

    #[test]
    fn exact_fit_does_not_change_pixels() {
        let src = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let dst = resize_rgba(&src, 2, 2, 2, 2, SampleSpace::Linear).unwrap();
        assert_eq!(dst, src);
    }
}
