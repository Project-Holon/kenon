//! Writes BLZ, the "backwards LZ" of the ARM9 overlays (`blz.rs` in the nds
//! crate reads it and has the layout).
//!
//! The game unpacks an overlay in place, from its end down, so a byte may
//! only be written once it was read. The start of the file therefore stays
//! as it is from the point where packing further saves nothing.

const LEAST: usize = 3;
const MOST: usize = 18;
/// Distances are stored less 3, in 12 bits.
const FAR: usize = 0xFFF + 3;

/// The longest match for each place of `data` in what comes before it, as
/// (length, distance).
fn matches(data: &[u8]) -> Vec<(usize, usize)> {
    let mut last = vec![usize::MAX; 1 << 16];
    let mut before = vec![usize::MAX; data.len()];
    let mut out = vec![(0, 0); data.len()];
    for i in 0..data.len().saturating_sub(LEAST - 1) {
        let key = (data[i] as usize) << 8 ^ (data[i + 1] as usize) << 4 ^ data[i + 2] as usize;
        let most = MOST.min(data.len() - i);
        let mut at = last[key];
        while at != usize::MAX && i - at <= FAR {
            let far = i - at;
            if far >= LEAST {
                let n = (0..most)
                    .take_while(|&k| data[at + k] == data[i + k])
                    .count();
                if n > out[i].0 {
                    out[i] = (n, far);
                    if n == most {
                        break;
                    }
                }
            }
            at = before[at];
        }
        before[i] = last[key];
        last[key] = i;
    }
    out
}

/// Packs an overlay. Data that packing would not make smaller comes back
/// with a footer that says it is stored.
pub fn compress(input: &[u8]) -> Vec<u8> {
    pack(input, 0, None).unwrap_or_default()
}

/// Packs `input` to exactly `size` bytes (a multiple of 4), with at least
/// the first `floor` bytes as they are. `None` when it cannot be that small.
/// The ARM9 goes this way: with its old size, every length the cartridge
/// keeps of it stays true.
pub fn compress_to(input: &[u8], floor: usize, size: usize) -> Option<Vec<u8>> {
    let out = pack(input, floor, Some(size))?;
    (out.len() == size && size.is_multiple_of(4)).then_some(out)
}

fn pack(input: &[u8], floor: usize, size: Option<usize>) -> Option<Vec<u8>> {
    let data: Vec<u8> = input[floor..].iter().rev().copied().collect();
    let found = matches(&data);
    // The cheapest way to the end from each place, in bits.
    let mut cost = vec![0usize; data.len() + 1];
    let mut step = vec![1usize; data.len()];
    for i in (0..data.len()).rev() {
        cost[i] = cost[i + 1] + 9;
        for n in LEAST..=found[i].0 {
            if cost[i + n] + 17 < cost[i] {
                (cost[i], step[i]) = (cost[i + n] + 17, n);
            }
        }
    }
    let mut packed: Vec<u8> = Vec::new();
    // Where to stop: the place that saves most, as (saved, data, packed).
    let mut best = (0, 0, 0);
    let (mut at, mut flags, mut bit) = (0, 0, 8);
    // For a given size, what must be saved before the 8 bytes of the footer
    // and up to 3 of padding: the writer stops there, and takes a shorter
    // match where a longer one would save too much.
    let goal = match size {
        Some(size) => Some((input.len() + 8).checked_sub(size)?),
        None => None,
    };
    while at < data.len() && goal.is_none_or(|g| best.0 < g) {
        if let Some(goal) = goal {
            let now = at as isize - packed.len() as isize - (bit == 8) as isize;
            let most = goal as isize + 3 - now + 2;
            if step[at] as isize > most {
                step[at] = if most < LEAST as isize {
                    1
                } else {
                    most as usize
                };
            }
        }
        if bit == 8 {
            (flags, bit) = (packed.len(), 0);
            packed.push(0);
        }
        if step[at] == 1 {
            packed.push(data[at]);
        } else {
            let token = (step[at] - 3) << 12 | (found[at].1 - 3);
            packed[flags] |= 0x80 >> bit;
            packed.extend_from_slice(&(token as u16).to_be_bytes());
        }
        at += step[at];
        bit += 1;
        let saved = at.saturating_sub(packed.len());
        if saved > best.0 {
            best = (saved, at, packed.len());
        }
    }
    let (saved, made, used) = best;
    if goal.is_some_and(|g| saved < g) {
        return None;
    }
    let kept = input.len() - made;
    let mut out = input[..kept].to_vec();
    // Flags of tokens past the stop were set in the last flag byte only:
    // the reader ends before it looks at them.
    out.extend(packed[..used].iter().rev());
    let pad = out.len().next_multiple_of(4) - out.len();
    out.extend(std::iter::repeat_n(0xFF, pad));
    let footer = 8 + pad;
    let encoded = used + footer;
    let total = out.len() + 8;
    if input.len() <= total {
        let mut stored = input.to_vec();
        stored.extend_from_slice(&[0; 8]);
        return Some(stored);
    }
    out.extend_from_slice(&((footer as u32) << 24 | encoded as u32).to_le_bytes());
    out.extend_from_slice(&((input.len() - total) as u32).to_le_bytes());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blz::decompress;

    /// Unpacks as the game does, in one buffer (aletheia
    /// `MIi_UncompressBackward`): every byte must be read before its place
    /// is written.
    fn in_place(packed: &[u8]) -> Vec<u8> {
        let n = packed.len();
        let word = |at: usize| u32::from_le_bytes(packed[at..at + 4].try_into().unwrap()) as usize;
        let (head, grow) = (word(n - 8), word(n - 4));
        let mut b = packed.to_vec();
        b.resize(n + grow, 0);
        let (stop, mut src, mut dst) = (n - (head & 0xFF_FFFF), n - (head >> 24), n + grow);
        while src > stop {
            src -= 1;
            let flags = b[src];
            for bit in 0..8 {
                if src <= stop {
                    break;
                }
                if flags & (0x80 >> bit) == 0 {
                    src -= 1;
                    dst -= 1;
                    assert!(dst >= src);
                    b[dst] = b[src];
                } else {
                    let token = (b[src - 1] as usize) << 8 | b[src - 2] as usize;
                    src -= 2;
                    for _ in 0..(token >> 12) + 3 {
                        dst -= 1;
                        assert!(dst >= src);
                        b[dst] = b[dst + (token & 0xFFF) + 3];
                    }
                }
            }
        }
        b
    }

    #[test]
    fn packs_and_unpacks() {
        let text = b"a row of words, a row of words, and a row of other words. ".repeat(40);
        let mut mixed: Vec<u8> = (0..3000u32).map(|i| ((i * i) >> 3) as u8).collect();
        mixed.extend_from_slice(&text);
        for data in [text.clone(), mixed, vec![0; 5000]] {
            let packed = compress(&data);
            assert!(packed.len() < data.len());
            assert_eq!(decompress(&packed).unwrap(), data);
            assert_eq!(in_place(&packed), data);
        }
    }

    /// The ARM9, packed to the size it has in the ROM, also after a change.
    #[test]
    fn the_roms_arm9() {
        let Some(path) = std::env::var_os("KENON_ROM") else {
            return;
        };
        let rom = crate::rom::Rom::open(path.as_ref()).unwrap();
        let header = rom.header().unwrap();
        let size = u32::from_le_bytes(header[0x2C..0x30].try_into().unwrap()) as usize;
        let mut data = rom.arm9().unwrap();
        for change in [0, 1, 40, 400] {
            for i in 0..change {
                let at = 0x9_A000 + i * 7;
                data[at] = data[at].wrapping_mul(31).wrapping_add(i as u8);
            }
            let packed = compress_to(&data, 0x4000, size).unwrap();
            assert_eq!(packed.len(), size);
            assert_eq!(packed[..0x4000], data[..0x4000]);
            assert_eq!(decompress(&packed).unwrap(), data);
            assert_eq!(in_place(&packed), data);
        }
        println!("smallest: {}", pack(&data, 0x4000, None).unwrap().len());
        assert!(compress_to(&data, 0x4000, size / 2).is_none());
    }

    /// Every packed overlay of the user's ROM, unpacked, packed and unpacked.
    #[test]
    fn the_roms_overlays() {
        let Some(path) = std::env::var_os("KENON_ROM") else {
            return;
        };
        let rom = crate::rom::Rom::open(path.as_ref()).unwrap();
        let mut count = 0;
        for n in 0..rom.overlays().len() {
            if rom.overlays()[n].compressed {
                let data = rom.overlay(n as u16).unwrap();
                let packed = compress(&data);
                assert_eq!(decompress(&packed).unwrap(), data, "{n}");
                if packed[packed.len() - 4..] != [0; 4] {
                    assert_eq!(in_place(&packed), data, "{n}");
                }
                count += 1;
            }
        }
        println!("{count} overlays packed again");
    }
}
