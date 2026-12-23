use anyhow::{bail, Result};

/// A monochrome QR code matrix where `true` denotes a dark module and `false` denotes a light module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrMatrix {
    pub version: usize,
    pub size: usize,
    pub modules: Vec<bool>,
}

impl QrMatrix {
    pub fn get(&self, x: usize, y: usize) -> bool {
        if x < self.size && y < self.size {
            self.modules[y * self.size + x]
        } else {
            false
        }
    }
}

struct VersionSpec {
    version: usize,
    size: usize,
    data_codewords: usize,
    ecc_codewords_per_block: usize,
    alignment_centers: &'static [usize],
}

// ISO/IEC 18004 single-block specs for Error Correction Level M (15% recovery), Versions 1–4.
const SPECS_M: [VersionSpec; 4] = [
    VersionSpec {
        version: 1,
        size: 21,
        data_codewords: 16,
        ecc_codewords_per_block: 10,
        alignment_centers: &[],
    },
    VersionSpec {
        version: 2,
        size: 25,
        data_codewords: 28,
        ecc_codewords_per_block: 16,
        alignment_centers: &[6, 18],
    },
    VersionSpec {
        version: 3,
        size: 29,
        data_codewords: 44,
        ecc_codewords_per_block: 26,
        alignment_centers: &[6, 22],
    },
    VersionSpec {
        version: 4,
        size: 33,
        data_codewords: 64,
        ecc_codewords_per_block: 36,
        alignment_centers: &[6, 26],
    },
];

/// Encodes `text` into a scannable ISO/IEC 18004 QR code (Byte mode, ECC Level M, Versions 1–4).
/// Supports up to 62 UTF-8 bytes — plenty for jig references, part codes, and short identifiers.
pub fn encode_qr(text: &str) -> Result<QrMatrix> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        bail!("QR code text is empty.");
    }

    // Header in Byte mode for V1–V9: 4-bit mode (0100) + 8-bit byte length = 12 bits.
    // Total data bits needed = 12 + 8 * len (rounded up to bytes).
    let spec = SPECS_M
        .iter()
        .find(|s| 12 + bytes.len() * 8 <= s.data_codewords * 8)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "QR payload is too long ({} bytes; max 62 bytes for 35×18mm label).",
                bytes.len()
            )
        })?;

    let mut bits = BitBuf::new();
    // Mode indicator: Byte = 0b0100
    bits.push(0b0100, 4);
    // Character count indicator: 8 bits for Versions 1–9
    bits.push(bytes.len() as u32, 8);
    for &b in bytes {
        bits.push(b as u32, 8);
    }

    let capacity_bits = spec.data_codewords * 8;
    // Terminator (up to 4 zero bits)
    let term_len = (capacity_bits - bits.len()).min(4);
    bits.push(0, term_len);
    // Pad to byte boundary
    while bits.len() % 8 != 0 {
        bits.push(0, 1);
    }

    let mut data_cw = bits.into_bytes();
    let pad_bytes = [0xECu8, 0x11u8];
    let mut pad_idx = 0;
    while data_cw.len() < spec.data_codewords {
        data_cw.push(pad_bytes[pad_idx % 2]);
        pad_idx += 1;
    }

    let ecc_cw = compute_reed_solomon(&data_cw, spec.ecc_codewords_per_block);

    let mut all_cw = Vec::with_capacity(data_cw.len() + ecc_cw.len());
    all_cw.extend_from_slice(&data_cw);
    all_cw.extend_from_slice(&ecc_cw);

    // Base template with function patterns reserved
    let size = spec.size;
    let mut base_modules = vec![false; size * size];
    let mut is_func = vec![false; size * size];

    place_finder_pattern(&mut base_modules, &mut is_func, size, 0, 0);
    place_finder_pattern(&mut base_modules, &mut is_func, size, size - 7, 0);
    place_finder_pattern(&mut base_modules, &mut is_func, size, 0, size - 7);

    // Timing patterns
    for i in 8..(size - 8) {
        let dark = i % 2 == 0;
        set_func(&mut base_modules, &mut is_func, size, i, 6, dark);
        set_func(&mut base_modules, &mut is_func, size, 6, i, dark);
    }

    // Alignment patterns (skip corners overlapping finder patterns)
    for &cy in spec.alignment_centers {
        for &cx in spec.alignment_centers {
            let overlaps_finder = (cx <= 8 && cy <= 8)
                || (cx >= size - 9 && cy <= 8)
                || (cx <= 8 && cy >= size - 9);
            if !overlaps_finder {
                place_alignment_pattern(&mut base_modules, &mut is_func, size, cx, cy);
            }
        }
    }

    // Reserve format info areas around finder patterns
    for i in 0..9 {
        if i != 6 {
            reserve_func(&mut is_func, size, 8, i);
            reserve_func(&mut is_func, size, i, 8);
        }
    }
    for i in 0..8 {
        reserve_func(&mut is_func, size, size - 1 - i, 8);
        reserve_func(&mut is_func, size, 8, size - 1 - i);
    }
    // Always-dark module at (8, 4 * version + 9) == (8, size - 8)
    set_func(&mut base_modules, &mut is_func, size, 8, size - 8, true);

    // Place data + ECC bits in standard upward/downward 2-column zig-zag
    let mut bit_idx = 0usize;
    let total_bits = all_cw.len() * 8;
    let mut right = size as isize - 1;
    let mut upward = true;

    while right > 0 {
        if right == 6 {
            right -= 1; // Skip vertical timing column
        }
        for step in 0..size {
            let y = if upward { size - 1 - step } else { step };
            for dx in 0..2 {
                let x = (right - dx) as usize;
                if !is_func[y * size + x] {
                    let dark = if bit_idx < total_bits {
                        let byte = all_cw[bit_idx / 8];
                        let bit = (byte >> (7 - (bit_idx % 8))) & 1;
                        bit != 0
                    } else {
                        false
                    };
                    base_modules[y * size + x] = dark;
                    bit_idx += 1;
                }
            }
        }
        right -= 2;
        upward = !upward;
    }

    // Evaluate all 8 mask patterns and choose the lowest penalty score
    let mut best_modules = base_modules.clone();
    let mut best_penalty = u32::MAX;

    for mask in 0..8u8 {
        let mut candidate = base_modules.clone();
        for y in 0..size {
            for x in 0..size {
                if !is_func[y * size + x] && apply_mask(mask, x, y) {
                    candidate[y * size + x] = !candidate[y * size + x];
                }
            }
        }
        write_format_info(&mut candidate, size, mask);
        let penalty = compute_penalty(&candidate, size);
        if penalty < best_penalty {
            best_penalty = penalty;
            best_modules = candidate;
        }
    }

    Ok(QrMatrix {
        version: spec.version,
        size,
        modules: best_modules,
    })
}

struct BitBuf {
    bits: Vec<bool>,
}

impl BitBuf {
    fn new() -> Self {
        Self { bits: Vec::new() }
    }

    fn len(&self) -> usize {
        self.bits.len()
    }

    fn push(&mut self, value: u32, num_bits: usize) {
        for i in (0..num_bits).rev() {
            self.bits.push(((value >> i) & 1) != 0);
        }
    }

    fn into_bytes(self) -> Vec<u8> {
        let mut out = Vec::with_capacity((self.bits.len() + 7) / 8);
        for chunk in self.bits.chunks(8) {
            let mut b = 0u8;
            for (i, &bit) in chunk.iter().enumerate() {
                if bit {
                    b |= 1 << (7 - i);
                }
            }
            out.push(b);
        }
        out
    }
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut res = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            res ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1D; // Primitive polynomial x^8 + x^4 + x^3 + x^2 + 1 (0x11D)
        }
        b >>= 1;
    }
    res
}

fn rs_generator_poly(degree: usize) -> Vec<u8> {
    let mut poly = vec![1u8];
    let mut root = 1u8;
    for _ in 0..degree {
        let mut next = vec![0u8; poly.len() + 1];
        for (i, &coeff) in poly.iter().enumerate() {
            next[i] ^= coeff;
            next[i + 1] ^= gf_mul(coeff, root);
        }
        poly = next;
        root = gf_mul(root, 2);
    }
    poly
}

fn compute_reed_solomon(data: &[u8], ecc_len: usize) -> Vec<u8> {
    let gen = rs_generator_poly(ecc_len);
    let mut rem = vec![0u8; ecc_len];
    for &byte in data {
        let factor = byte ^ rem[0];
        rem.remove(0);
        rem.push(0);
        if factor != 0 {
            for i in 0..ecc_len {
                rem[i] ^= gf_mul(gen[i + 1], factor);
            }
        }
    }
    rem
}

fn set_func(modules: &mut [bool], is_func: &mut [bool], size: usize, x: usize, y: usize, dark: bool) {
    modules[y * size + x] = dark;
    is_func[y * size + x] = true;
}

fn reserve_func(is_func: &mut [bool], size: usize, x: usize, y: usize) {
    is_func[y * size + x] = true;
}

fn place_finder_pattern(
    modules: &mut [bool],
    is_func: &mut [bool],
    size: usize,
    ox: usize,
    oy: usize,
) {
    for dy in -1isize..=7 {
        for dx in -1isize..=7 {
            let x = ox as isize + dx;
            let y = oy as isize + dy;
            if x < 0 || y < 0 || x >= size as isize || y >= size as isize {
                continue;
            }
            let dark = if (0..=6).contains(&dx) && (0..=6).contains(&dy) {
                let edge = dx == 0 || dx == 6 || dy == 0 || dy == 6;
                let center = (2..=4).contains(&dx) && (2..=4).contains(&dy);
                edge || center
            } else {
                false // White separator
            };
            set_func(modules, is_func, size, x as usize, y as usize, dark);
        }
    }
}

fn place_alignment_pattern(
    modules: &mut [bool],
    is_func: &mut [bool],
    size: usize,
    cx: usize,
    cy: usize,
) {
    for dy in -2isize..=2 {
        for dx in -2isize..=2 {
            let dist = dx.abs().max(dy.abs());
            let dark = dist != 1;
            set_func(
                modules,
                is_func,
                size,
                (cx as isize + dx) as usize,
                (cy as isize + dy) as usize,
                dark,
            );
        }
    }
}

fn apply_mask(mask: u8, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (x + y) % 3 == 0,
        4 => ((y / 2) + (x / 3)) % 2 == 0,
        5 => ((x * y) % 2) + ((x * y) % 3) == 0,
        6 => (((x * y) % 2) + ((x * y) % 3)) % 2 == 0,
        _ => (((x + y) % 2) + ((x * y) % 3)) % 2 == 0,
    }
}

// Compute BCH(15,5) format bits for Error Correction Level M (0b00) and mask 0..7.
fn format_bits_m(mask: u8) -> u16 {
    let data = ((0b00u16) << 3) | (mask as u16 & 0b111);
    let mut rem = data << 10;
    for i in (10..=14).rev() {
        if ((rem >> i) & 1) != 0 {
            rem ^= 0x537 << (i - 10);
        }
    }
    ((data << 10) | rem) ^ 0x5412
}

fn write_format_info(modules: &mut [bool], size: usize, mask: u8) {
    let bits = format_bits_m(mask);
    // Copy 1: around top-left finder
    for i in 0..6 {
        modules[i * size + 8] = ((bits >> i) & 1) != 0;
    }
    modules[7 * size + 8] = ((bits >> 6) & 1) != 0;
    modules[8 * size + 8] = ((bits >> 7) & 1) != 0;
    modules[8 * size + 7] = ((bits >> 8) & 1) != 0;
    for i in 9..15 {
        modules[8 * size + (14 - i)] = ((bits >> i) & 1) != 0;
    }

    // Copy 2: top-right & bottom-left
    for i in 0..8 {
        modules[8 * size + (size - 1 - i)] = ((bits >> i) & 1) != 0;
    }
    for i in 8..15 {
        modules[(size - 15 + i) * size + 8] = ((bits >> i) & 1) != 0;
    }
}

fn compute_penalty(modules: &[bool], size: usize) -> u32 {
    let mut penalty = 0u32;

    // Rule 1: 5+ consecutive modules of same color in rows and columns
    for y in 0..size {
        let mut run_len = 1u32;
        for x in 1..size {
            if modules[y * size + x] == modules[y * size + (x - 1)] {
                run_len += 1;
            } else {
                if run_len >= 5 {
                    penalty += 3 + (run_len - 5);
                }
                run_len = 1;
            }
        }
        if run_len >= 5 {
            penalty += 3 + (run_len - 5);
        }
    }
    for x in 0..size {
        let mut run_len = 1u32;
        for y in 1..size {
            if modules[y * size + x] == modules[(y - 1) * size + x] {
                run_len += 1;
            } else {
                if run_len >= 5 {
                    penalty += 3 + (run_len - 5);
                }
                run_len = 1;
            }
        }
        if run_len >= 5 {
            penalty += 3 + (run_len - 5);
        }
    }

    // Rule 2: 2x2 blocks of same color
    for y in 0..(size - 1) {
        for x in 0..(size - 1) {
            let c = modules[y * size + x];
            if modules[y * size + x + 1] == c
                && modules[(y + 1) * size + x] == c
                && modules[(y + 1) * size + x + 1] == c
            {
                penalty += 3;
            }
        }
    }

    // Rule 4: dark/light balance
    let dark_count = modules.iter().filter(|&&m| m).count() as f32;
    let pct = (dark_count * 100.0) / (size * size) as f32;
    let deviation = ((pct - 50.0).abs() / 5.0).floor() as u32;
    penalty += deviation * 10;

    penalty
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_qr_versions_and_finder_patterns() -> Result<()> {
        // Short jig reference -> Version 1 (21x21)
        let q1 = encode_qr("JC4081")?;
        assert_eq!(q1.version, 1);
        assert_eq!(q1.size, 21);

        // Verify top-left finder outer corners and center
        assert!(q1.get(0, 0));
        assert!(q1.get(6, 0));
        assert!(q1.get(0, 6));
        assert!(q1.get(6, 6));
        assert!(!q1.get(1, 1));
        assert!(q1.get(3, 3));
        // Separator white border
        assert!(!q1.get(7, 0));
        assert!(!q1.get(0, 7));
        // Dark module
        assert!(q1.get(8, q1.size - 8));
        // Deterministic
        assert_eq!(q1, encode_qr("JC4081")?);

        // Longer payloads step up cleanly through Versions 2, 3, and 4
        let q2 = encode_qr("12345678901234567890")?;
        assert_eq!(q2.version, 2);
        assert_eq!(q2.size, 25);

        let q3 = encode_qr("123456789012345678901234567890")?;
        assert_eq!(q3.version, 3);
        assert_eq!(q3.size, 29);

        let q4 = encode_qr("12345678901234567890123456789012345678901234567890")?;
        assert_eq!(q4.version, 4);
        assert_eq!(q4.size, 33);

        Ok(())
    }

    #[test]
    fn test_qr_payload_too_long_or_empty_returns_err() {
        assert!(encode_qr("").is_err());
        let too_long = "A".repeat(63);
        assert!(encode_qr(&too_long).is_err());
    }
}
