//! Pure-`std` PNG encoding, base64, SHA-256 and Set-of-Mark ref overlay helpers.
//!
//! Only DEFLATE stored (uncompressed) blocks are needed so the PNG encoder stays
//! deterministic, dependency-free and byte-for-byte reproducible.

use aiweb_core::layout::Rect;

/// Encodes `bytes` as standard RFC 4648 base64 with `=` padding (no line breaks).
pub fn base64_encode(bytes: &[u8]) -> String {
    let _ = bytes;
    String::new()
}

/// Lowercase hex SHA-256 of arbitrary bytes.
pub fn sha256_hex_bytes(bytes: &[u8]) -> String {
    let _ = bytes;
    String::new()
}

/// Encodes a top-down BGRA pixel buffer (`bgra.len() == width * height * 4`) into
/// a valid 32-bit RGBA PNG stream (deterministic stored-block zlib stream).
pub fn encode_bgra_png(bgra: &[u8], width: usize, height: usize) -> Result<Vec<u8>, String> {
    let _ = (bgra, width, height);
    Err("not_implemented".to_string())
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
    let _ = (bgra, img_w, img_h, rect, bgr, thickness);
}

/// Fills a solid rectangle (clipped) in a BGRA buffer.
pub fn fill_rect(bgra: &mut [u8], img_w: usize, img_h: usize, rect: Rect, bgr: (u8, u8, u8)) {
    let _ = (bgra, img_w, img_h, rect, bgr);
}
