//! Pure-`std` PNG encoding, base64, SHA-256 and Set-of-Mark ref overlay helpers.
//!
//! Only DEFLATE stored (uncompressed) blocks are needed so the PNG encoder stays
//! deterministic, dependency-free and byte-for-byte reproducible.
//!
//! Honesty boundary: these are deterministic byte/pixel codecs for the native
//! software rasterizer output, not a general-purpose imaging library.

use aiweb_core::layout::Rect;

const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encodes `bytes` as standard RFC 4648 base64 with `=` padding (no line breaks).
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64_ALPHABET[((triple >> 18) & 0x3F) as usize] as char);
        out.push(BASE64_ALPHABET[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() >= 2 {
            out.push(BASE64_ALPHABET[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() == 3 {
            out.push(BASE64_ALPHABET[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Decodes standard RFC 4648 base64 (with optional `=` padding and ASCII
/// whitespace ignored). Rejects invalid alphabet characters or bad lengths.
pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut clean = Vec::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        clean.push(b);
    }
    if clean.len() % 4 != 0 {
        return Err("base64 length is not a multiple of 4".to_string());
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for (group_idx, group) in clean.chunks(4).enumerate() {
        let last_group = group_idx + 1 == clean.len() / 4;
        let pad = group.iter().filter(|&&b| b == b'=').count();
        if pad > 2 || (!last_group && pad != 0) || (pad == 1 && group[3] != b'=') {
            return Err("invalid base64 padding".to_string());
        }
        let mut vals = [0u8; 4];
        for i in 0..4 {
            if group[i] == b'=' {
                vals[i] = 0;
            } else {
                vals[i] = base64_value(group[i]).ok_or_else(|| {
                    format!("invalid base64 character at group {group_idx} position {i}")
                })?;
            }
        }
        let triple = ((vals[0] as u32) << 18)
            | ((vals[1] as u32) << 12)
            | ((vals[2] as u32) << 6)
            | (vals[3] as u32);
        out.push(((triple >> 16) & 0xFF) as u8);
        if pad < 2 {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
        if pad == 0 {
            out.push((triple & 0xFF) as u8);
        }
    }
    Ok(out)
}

fn base64_value(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

const SHA256_INITIAL: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_compress(state: &mut [u32; 8], block: &[u8]) {
    let mut w = [0u32; 64];
    for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
        w[i] = u32::from_be_bytes(*chunk);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let mut a = state[0];
    let mut b = state[1];
    let mut c = state[2];
    let mut d = state[3];
    let mut e = state[4];
    let mut f = state[5];
    let mut g = state[6];
    let mut h = state[7];
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

/// Lowercase hex SHA-256 of arbitrary bytes (pure `std`, FIPS 180-4).
pub fn sha256_hex_bytes(bytes: &[u8]) -> String {
    let mut padded = Vec::with_capacity((bytes.len() + 72) / 64 * 64);
    padded.extend_from_slice(bytes);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    padded.extend_from_slice(&bit_len.to_be_bytes());
    let mut state = SHA256_INITIAL;
    for block in padded.as_chunks::<64>().0 {
        sha256_compress(&mut state, block);
    }
    let mut out = String::with_capacity(64);
    for word in state {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    crc ^ 0xFFFF_FFFF
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for chunk in bytes.chunks(5552) {
        for &byte in chunk {
            a += byte as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

fn write_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Encodes a top-down BGRA pixel buffer (`bgra.len() == width * height * 4`) into
/// a valid 32-bit RGBA PNG stream (deterministic stored-block zlib stream).
pub fn encode_bgra_png(bgra: &[u8], width: usize, height: usize) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("PNG width and height must be positive".to_string());
    }
    let expected = width
        .checked_mul(height)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "PNG dimensions overflow".to_string())?;
    if bgra.len() != expected {
        return Err(format!(
            "BGRA buffer length {} does not match width*height*4 ({expected})",
            bgra.len()
        ));
    }

    let stride = width
        .checked_mul(4)
        .ok_or_else(|| "PNG stride overflow".to_string())?;
    let mut raw = Vec::with_capacity((stride + 1) * height);
    for row in bgra.chunks_exact(stride) {
        raw.push(0); // filter type 0 (None)
        for px in row.as_chunks::<4>().0 {
            raw.push(px[2]); // R
            raw.push(px[1]); // G
            raw.push(px[0]); // B
            raw.push(255); // A forced opaque
        }
    }

    // zlib stream: header 0x78 0x01 + stored DEFLATE blocks (max 65535 bytes) + Adler32.
    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut pos = 0;
    while pos < raw.len() {
        let len = (raw.len() - pos).min(65535);
        let bfinal: u8 = if pos + len == raw.len() { 1 } else { 0 };
        // Stored blocks start on a byte boundary; BTYPE=00 leaves 5 padding bits = 0.
        zlib.push(bfinal);
        let len_u16 = len as u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&(!len_u16).to_le_bytes());
        zlib.extend_from_slice(&raw[pos..pos + len]);
        pos += len;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut out = Vec::with_capacity(zlib.len() + 64);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(height as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // bit depth 8, RGBA (color type 6)
    write_png_chunk(&mut out, b"IHDR", &ihdr);
    write_png_chunk(&mut out, b"IDAT", &zlib);
    write_png_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

fn write_pixel(bgra: &mut [u8], img_w: usize, x: usize, y: usize, bgr: (u8, u8, u8)) {
    let Some(idx) = y
        .checked_mul(img_w)
        .and_then(|v| v.checked_add(x))
        .and_then(|v| v.checked_mul(4))
    else {
        return;
    };
    if idx + 4 <= bgra.len() {
        bgra[idx] = bgr.0;
        bgra[idx + 1] = bgr.1;
        bgra[idx + 2] = bgr.2;
        bgra[idx + 3] = 255;
    }
}

/// Fills a solid rectangle (clipped) in a BGRA buffer.
pub fn fill_rect(bgra: &mut [u8], img_w: usize, img_h: usize, rect: Rect, bgr: (u8, u8, u8)) {
    if img_w == 0 || img_h == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    if !rect.x.is_finite() || !rect.y.is_finite() || !rect.w.is_finite() || !rect.h.is_finite() {
        return;
    }
    let x0 = rect.x.floor().max(0.0).min(img_w as f32) as usize;
    let y0 = rect.y.floor().max(0.0).min(img_h as f32) as usize;
    let x1 = (rect.x + rect.w).ceil().max(0.0).min(img_w as f32) as usize;
    let y1 = (rect.y + rect.h).ceil().max(0.0).min(img_h as f32) as usize;
    for y in y0..y1 {
        for x in x0..x1 {
            write_pixel(bgra, img_w, x, y, bgr);
        }
    }
}

/// Draws an axis-aligned outline rectangle in a BGRA buffer. Out-of-bounds
/// coordinates are clipped safely; never panics on empty/out-of-range rects.
pub fn draw_rect_outline(
    bgra: &mut [u8],
    img_w: usize,
    img_h: usize,
    rect: Rect,
    bgr: (u8, u8, u8),
    thickness: usize,
) {
    let t = thickness.max(1) as f32;
    fill_rect(
        bgra,
        img_w,
        img_h,
        Rect {
            x: rect.x,
            y: rect.y,
            w: rect.w,
            h: t,
        },
        bgr,
    );
    fill_rect(
        bgra,
        img_w,
        img_h,
        Rect {
            x: rect.x,
            y: rect.y + rect.h - t,
            w: rect.w,
            h: t,
        },
        bgr,
    );
    fill_rect(
        bgra,
        img_w,
        img_h,
        Rect {
            x: rect.x,
            y: rect.y,
            w: t,
            h: rect.h,
        },
        bgr,
    );
    fill_rect(
        bgra,
        img_w,
        img_h,
        Rect {
            x: rect.x + rect.w - t,
            y: rect.y,
            w: t,
            h: rect.h,
        },
        bgr,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_png_rgba(png: &[u8]) -> (usize, usize, Vec<u8>) {
        assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
        let mut pos = 8;
        let mut w = 0usize;
        let mut h = 0usize;
        let mut idat = Vec::new();
        let mut saw_iend = false;
        while pos + 12 <= png.len() {
            let len =
                u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
            let kind = &png[pos + 4..pos + 8];
            let data = &png[pos + 8..pos + 8 + len];
            let crc_expected = u32::from_be_bytes([
                png[pos + 8 + len],
                png[pos + 9 + len],
                png[pos + 10 + len],
                png[pos + 11 + len],
            ]);
            let mut crc_input = kind.to_vec();
            crc_input.extend_from_slice(data);
            assert_eq!(crc32(&crc_input), crc_expected, "PNG chunk CRC mismatch");
            match kind {
                b"IHDR" => {
                    assert_eq!(len, 13);
                    w = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
                    h = u32::from_be_bytes([data[4], data[5], data[6], data[7]]) as usize;
                    assert_eq!(&data[8..13], &[8, 6, 0, 0, 0]);
                }
                b"IDAT" => idat.extend_from_slice(data),
                b"IEND" => {
                    assert_eq!(len, 0);
                    saw_iend = true;
                    pos += 12;
                    break;
                }
                _ => {}
            }
            pos += 12 + len;
        }
        assert!(saw_iend, "IEND chunk present");
        assert_eq!(pos, png.len(), "no trailing bytes after IEND");

        // Minimal zlib + stored DEFLATE block decoder.
        assert_eq!(&idat[0..2], &[0x78, 0x01]);
        let mut p = 2;
        let mut raw = Vec::new();
        loop {
            let hdr = idat[p];
            assert_eq!(hdr & 0x06, 0, "expected stored block BTYPE=00");
            p += 1;
            let len = u16::from_le_bytes([idat[p], idat[p + 1]]);
            let nlen = u16::from_le_bytes([idat[p + 2], idat[p + 3]]);
            assert_eq!(len, !nlen, "LEN/NLEN complement");
            p += 4;
            raw.extend_from_slice(&idat[p..p + len as usize]);
            p += len as usize;
            if hdr & 1 == 1 {
                break;
            }
        }
        let adler_expected = u32::from_be_bytes([idat[p], idat[p + 1], idat[p + 2], idat[p + 3]]);
        assert_eq!(adler32(&raw), adler_expected, "Adler32 checksum");

        let stride = w * 4 + 1;
        assert_eq!(raw.len(), stride * h);
        let mut rgba = Vec::with_capacity(w * h * 4);
        for row in raw.chunks_exact(stride) {
            assert_eq!(row[0], 0, "filter byte None");
            rgba.extend_from_slice(&row[1..]);
        }
        (w, h, rgba)
    }

    #[test]
    fn base64_rfc4648_vectors_and_roundtrip() {
        let vectors: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
        ];
        for (input, expected) in vectors {
            assert_eq!(base64_encode(input), *expected);
            assert_eq!(base64_decode(expected).unwrap(), input.to_vec());
        }
        assert_eq!(base64_encode(&[0xff, 0xee]), "/+4=");
        assert_eq!(base64_decode("/+4=").unwrap(), vec![0xff, 0xee]);
        assert!(base64_decode("abc").is_err());
        assert!(base64_decode("ab!c").is_err());
        assert!(base64_decode("====").is_err());
    }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            sha256_hex_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex_bytes(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            sha256_hex_bytes(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn png_encodes_multiblock_rgba_and_rejects_bad_input() {
        // 300x60 -> raw scanline bytes = 300*4+1 per row * 60 = 72060 > 65535 (multi stored block).
        let (w, h) = (300usize, 60usize);
        let mut bgra = vec![0u8; w * h * 4];
        for (i, px) in bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            px[0] = (i % 251) as u8; // B
            px[1] = ((i / 3) % 251) as u8; // G
            px[2] = ((i / 7) % 251) as u8; // R
            px[3] = 128;
        }
        let png = encode_bgra_png(&bgra, w, h).unwrap();
        let (dw, dh, rgba) = decode_png_rgba(&png);
        assert_eq!((dw, dh), (w, h));
        for (idx, src) in bgra.as_chunks::<4>().0.iter().enumerate() {
            let dst = &rgba[idx * 4..idx * 4 + 4];
            assert_eq!(dst, &[src[2], src[1], src[0], 255]);
        }
        assert!(encode_bgra_png(&bgra[..bgra.len() - 1], w, h).is_err());
        assert!(encode_bgra_png(&[], 0, 10).is_err());
        assert!(encode_bgra_png(&[], 10, 0).is_err());
    }

    #[test]
    fn rect_drawing_clips_without_panicking() {
        let mut bgra = vec![0u8; 16 * 16 * 4];
        fill_rect(
            &mut bgra,
            16,
            16,
            Rect {
                x: -4.0,
                y: -4.0,
                w: 8.0,
                h: 8.0,
            },
            (1, 2, 3),
        );
        assert_eq!(&bgra[0..4], &[1, 2, 3, 255]);
        assert_eq!(&bgra[4 * 4 * 16..4 * 4 * 16 + 4], &[0, 0, 0, 0]);
        draw_rect_outline(
            &mut bgra,
            16,
            16,
            Rect {
                x: 2.0,
                y: 2.0,
                w: 8.0,
                h: 8.0,
            },
            (9, 8, 7),
            2,
        );
        let top_px = ((2 * 16 + 4) * 4) as usize;
        assert_eq!(&bgra[top_px..top_px + 4], &[9, 8, 7, 255]);
        // Fully offscreen / NaN / tiny buffer never panic.
        fill_rect(
            &mut bgra,
            16,
            16,
            Rect {
                x: 1000.0,
                y: 1000.0,
                w: 5.0,
                h: 5.0,
            },
            (1, 1, 1),
        );
        fill_rect(
            &mut bgra,
            16,
            16,
            Rect {
                x: f32::NAN,
                y: 0.0,
                w: 5.0,
                h: 5.0,
            },
            (1, 1, 1),
        );
        draw_rect_outline(
            &mut bgra[..7],
            16,
            16,
            Rect {
                x: 0.0,
                y: 0.0,
                w: 10.0,
                h: 10.0,
            },
            (1, 1, 1),
            3,
        );
    }
}
