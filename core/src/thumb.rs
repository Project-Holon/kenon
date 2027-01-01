//! Runs one of the game's own functions to see what it answers.
//!
//! Some lists in the game's code are only reached through code: which song a
//! trainer class has, say. A hack may move such a list, or write another way
//! to look it up. Asking the cartridge's own function gives the right answer
//! either way. This runs the Thumb instructions the functions are made of
//! (ARMv4T, and `blx` as a call), on the code images and a little memory of
//! its own. The caller says which calls are answered for it. Anything it does
//! not know ends the run with `None`.

use crate::code::{CodeImages, Image};

/// Where the run's own memory is: no image loads there.
const RAM: u32 = 0x0300_0000;
const RAM_SIZE: usize = 0x1000;
/// The first address of it for the caller's values; the stack is at its end.
pub const SCRATCH: u32 = RAM;
/// Returning here ends the run.
const END: u32 = 0xFFFF_FFF0;
const STEPS: usize = 20_000;

/// What to do with a call, by its address and r0 to r3.
pub enum Call {
    /// It returns this.
    Answer(u32),
    /// Run it as well.
    Run,
}

pub struct Run<'a> {
    code: &'a CodeImages,
    images: &'a [Image],
    ram: Vec<u8>,
    /// What it read from the images: the address and the length.
    pub reads: Vec<(Image, u32, u32)>,
    /// The instructions it ran, the same way.
    pub ran: Vec<(Image, u32, u32)>,
    r: [u32; 16],
    n: bool,
    z: bool,
    c: bool,
    v: bool,
}

impl<'a> Run<'a> {
    /// `images` are the parts the function and its data are in.
    pub fn new(code: &'a CodeImages, images: &'a [Image]) -> Self {
        Run {
            code,
            images,
            ram: vec![0; RAM_SIZE],
            reads: Vec::new(),
            ran: Vec::new(),
            r: [0; 16],
            n: false,
            z: false,
            c: false,
            v: false,
        }
    }

    fn load(&mut self, at: u32, len: usize) -> Option<u32> {
        if !(at as usize).is_multiple_of(len) {
            return None;
        }
        let own = at.wrapping_sub(RAM) as usize;
        let bytes = if own < RAM_SIZE {
            self.ram.get(own..own + len)?
        } else {
            let (image, bytes) = self
                .images
                .iter()
                .find_map(|&i| Some((i, self.code.read(i, at, len)?)))?;
            self.reads.push((image, at, len as u32));
            bytes
        };
        Some(bytes.iter().rev().fold(0, |v, &b| v << 8 | u32::from(b)))
    }

    fn fetch(&mut self, pc: u32) -> Option<u16> {
        let code = self.code;
        let (image, op) = self
            .images
            .iter()
            .find_map(|&i| Some((i, code.u16_at(i, pc)?)))?;
        self.ran.push((image, pc, 2));
        Some(op)
    }

    /// Writes to the run's own memory; anywhere else the function would
    /// change the game.
    fn store(&mut self, at: u32, len: usize, value: u32) -> Option<()> {
        let own = at.wrapping_sub(RAM) as usize;
        if own >= RAM_SIZE || !(at as usize).is_multiple_of(len) {
            return None;
        }
        let bytes = self.ram.get_mut(own..own + len)?;
        bytes.copy_from_slice(&value.to_le_bytes()[..len]);
        Some(())
    }

    pub fn u16_at(&mut self, at: u32) -> Option<u16> {
        self.load(at, 2).map(|v| v as u16)
    }

    pub fn set_u16(&mut self, at: u32, value: u16) -> Option<()> {
        self.store(at, 2, u32::from(value))
    }

    fn flags(&mut self, value: u32) -> u32 {
        self.n = value >> 31 == 1;
        self.z = value == 0;
        value
    }

    fn add(&mut self, a: u32, b: u32, carry: bool) -> u32 {
        let wide = u64::from(a) + u64::from(b) + u64::from(carry);
        let value = wide as u32;
        self.c = wide >> 32 != 0;
        self.v = (a ^ value) & (b ^ value) & 0x8000_0000 != 0;
        self.flags(value)
    }

    fn sub(&mut self, a: u32, b: u32) -> u32 {
        self.add(a, !b, true)
    }

    fn shift(&mut self, kind: u16, value: u32, by: u32) -> u32 {
        let out = match (kind, by) {
            (_, 0) => value,
            (0, 1..=32) => {
                self.c = value >> (32 - by) & 1 == 1;
                value.checked_shl(by).unwrap_or(0)
            }
            (1, 1..=32) => {
                self.c = value >> (by - 1) & 1 == 1;
                value.checked_shr(by).unwrap_or(0)
            }
            (2, _) => {
                let by = by.min(32);
                self.c = (value as i32 >> (by - 1).min(31)) & 1 == 1;
                (value as i32 >> by.min(31)) as u32
            }
            (3, _) => {
                let out = value.rotate_right(by & 31);
                self.c = out >> 31 == 1;
                out
            }
            _ => {
                self.c = false;
                0
            }
        };
        self.flags(out)
    }

    fn holds(&self, condition: u16) -> Option<bool> {
        Some(match condition {
            0 => self.z,
            1 => !self.z,
            2 => self.c,
            3 => !self.c,
            4 => self.n,
            5 => !self.n,
            6 => self.v,
            7 => !self.v,
            8 => self.c && !self.z,
            9 => !self.c || self.z,
            10 => self.n == self.v,
            11 => self.n != self.v,
            12 => !self.z && self.n == self.v,
            13 => self.z || self.n != self.v,
            _ => return None,
        })
    }

    /// Calls the Thumb function at `at`; gives its r0.
    pub fn call(
        &mut self,
        at: u32,
        args: [u32; 4],
        calls: &dyn Fn(u32, &[u32; 4]) -> Call,
    ) -> Option<u32> {
        self.r[..4].copy_from_slice(&args);
        self.r[13] = RAM + RAM_SIZE as u32;
        self.r[14] = END | 1;
        let mut pc = at & !1;
        for _ in 0..STEPS {
            if pc == END {
                return Some(self.r[0]);
            }
            pc = self.step(pc, calls)?;
        }
        None
    }

    /// Runs one instruction; gives where the next one is.
    fn step(&mut self, pc: u32, calls: &dyn Fn(u32, &[u32; 4]) -> Call) -> Option<u32> {
        let op = self.fetch(pc)?;
        let next = pc.wrapping_add(2);
        let reg = |at: u16| (op >> at & 7) as usize;
        let (d, s, o) = (reg(0), reg(3), reg(6));
        let imm8 = u32::from(op & 0xFF);
        let high = reg(8);
        match op >> 12 {
            0 | 1 => {
                let kind = op >> 11 & 3;
                if kind < 3 {
                    let by = match (kind, u32::from(op >> 6 & 31)) {
                        (1 | 2, 0) => 32,
                        (_, by) => by,
                    };
                    self.r[d] = self.shift(kind, self.r[s], by);
                } else {
                    let b = if op >> 10 & 1 == 1 {
                        o as u32
                    } else {
                        self.r[o]
                    };
                    self.r[d] = if op >> 9 & 1 == 1 {
                        self.sub(self.r[s], b)
                    } else {
                        self.add(self.r[s], b, false)
                    };
                }
            }
            2 | 3 => match op >> 11 & 3 {
                0 => self.r[high] = self.flags(imm8),
                1 => {
                    self.sub(self.r[high], imm8);
                }
                2 => self.r[high] = self.add(self.r[high], imm8, false),
                _ => self.r[high] = self.sub(self.r[high], imm8),
            },
            4 if op >> 10 == 0x10 => {
                let (a, b) = (self.r[d], self.r[s]);
                let by = b & 0xFF;
                match op >> 6 & 15 {
                    0 => self.r[d] = self.flags(a & b),
                    1 => self.r[d] = self.flags(a ^ b),
                    2 => self.r[d] = self.shift(0, a, by),
                    3 => self.r[d] = self.shift(1, a, by),
                    4 => self.r[d] = self.shift(2, a, by),
                    5 => self.r[d] = self.add(a, b, self.c),
                    6 => self.r[d] = self.add(a, !b, self.c),
                    7 => self.r[d] = self.shift(3, a, by),
                    8 => {
                        self.flags(a & b);
                    }
                    9 => self.r[d] = self.sub(0, b),
                    10 => {
                        self.sub(a, b);
                    }
                    11 => {
                        self.add(a, b, false);
                    }
                    12 => self.r[d] = self.flags(a | b),
                    13 => self.r[d] = self.flags(a.wrapping_mul(b)),
                    14 => self.r[d] = self.flags(a & !b),
                    _ => self.r[d] = self.flags(!b),
                }
            }
            4 if op >> 10 == 0x11 => {
                let d = d | (op >> 4 & 8) as usize;
                let s = (op >> 3 & 15) as usize;
                let value = |r: &[u32; 16], i: usize| {
                    if i == 15 {
                        pc.wrapping_add(4)
                    } else {
                        r[i]
                    }
                };
                let b = value(&self.r, s);
                match op >> 8 & 3 {
                    0 | 2 => {
                        let out = if op >> 8 & 3 == 0 {
                            value(&self.r, d).wrapping_add(b)
                        } else {
                            b
                        };
                        if d == 15 {
                            return Some(out & !1);
                        }
                        self.r[d] = out;
                    }
                    1 => {
                        self.sub(value(&self.r, d), b);
                    }
                    // blx to a register: a call
                    _ if op >> 7 & 1 == 1 => return self.goes(b, next, calls),
                    _ => return (b & 1 == 1).then_some(b & !1),
                }
            }
            4 => {
                let at = (pc.wrapping_add(4) & !3).wrapping_add(imm8 * 4);
                self.r[high] = self.load(at, 4)?;
            }
            5 => {
                let at = self.r[s].wrapping_add(self.r[o]);
                match op >> 9 & 7 {
                    0 => self.store(at, 4, self.r[d])?,
                    1 => self.store(at, 2, self.r[d])?,
                    2 => self.store(at, 1, self.r[d])?,
                    3 => self.r[d] = self.load(at, 1)? as u8 as i8 as u32,
                    4 => self.r[d] = self.load(at, 4)?,
                    5 => self.r[d] = self.load(at, 2)?,
                    6 => self.r[d] = self.load(at, 1)?,
                    _ => self.r[d] = self.load(at, 2)? as u16 as i16 as u32,
                }
            }
            6..=8 => {
                let len = match op >> 12 {
                    6 => 4,
                    7 => 1,
                    _ => 2,
                };
                let at = self.r[s].wrapping_add(u32::from(op >> 6 & 31) * len);
                if op >> 11 & 1 == 1 {
                    self.r[d] = self.load(at, len as usize)?;
                } else {
                    self.store(at, len as usize, self.r[d])?;
                }
            }
            9 => {
                let at = self.r[13].wrapping_add(imm8 * 4);
                if op >> 11 & 1 == 1 {
                    self.r[high] = self.load(at, 4)?;
                } else {
                    self.store(at, 4, self.r[high])?;
                }
            }
            10 => {
                let from = if op >> 11 & 1 == 1 {
                    self.r[13]
                } else {
                    pc.wrapping_add(4) & !3
                };
                self.r[high] = from.wrapping_add(imm8 * 4);
            }
            11 => match op >> 8 & 15 {
                0 => {
                    let by = u32::from(op & 0x7F) * 4;
                    self.r[13] = if op >> 7 & 1 == 1 {
                        self.r[13].wrapping_sub(by)
                    } else {
                        self.r[13].wrapping_add(by)
                    };
                }
                4 | 5 => {
                    let lr = (op >> 8 & 1 == 1).then_some(14);
                    for i in lr
                        .into_iter()
                        .chain((0..8).rev().filter(|i| op >> i & 1 == 1))
                    {
                        self.r[13] = self.r[13].wrapping_sub(4);
                        self.store(self.r[13], 4, self.r[i])?;
                    }
                }
                12 | 13 => {
                    for i in (0..8).filter(|i| op >> i & 1 == 1) {
                        self.r[i] = self.load(self.r[13], 4)?;
                        self.r[13] = self.r[13].wrapping_add(4);
                    }
                    if op >> 8 & 1 == 1 {
                        let to = self.load(self.r[13], 4)?;
                        self.r[13] = self.r[13].wrapping_add(4);
                        return (to & 1 == 1).then_some(to & !1);
                    }
                }
                _ => return None,
            },
            12 => {
                for i in (0..8).filter(|i| op >> i & 1 == 1) {
                    if op >> 11 & 1 == 1 {
                        self.r[i] = self.load(self.r[high], 4)?;
                    } else {
                        self.store(self.r[high], 4, self.r[i])?;
                    }
                    self.r[high] = self.r[high].wrapping_add(4);
                }
            }
            13 => {
                if self.holds(op >> 8 & 15)? {
                    let by = (op & 0xFF) as u8 as i8 as i32 * 2;
                    return Some(pc.wrapping_add(4).wrapping_add(by as u32));
                }
            }
            14 if op >> 11 == 0x1C => {
                let by = (i32::from(op & 0x7FF) << 21) >> 20;
                return Some(pc.wrapping_add(4).wrapping_add(by as u32));
            }
            15 if op >> 11 == 0x1E => {
                let low = self.fetch(next)?;
                let by = (i32::from(op & 0x7FF) << 21) >> 9;
                let to = pc
                    .wrapping_add(4)
                    .wrapping_add(by as u32)
                    .wrapping_add(u32::from(low & 0x7FF) * 2);
                let after = next.wrapping_add(2);
                return match low >> 11 {
                    0x1F => self.goes(to | 1, after, calls),
                    0x1D => self.goes(to & !3, after, calls),
                    _ => None,
                };
            }
            _ => return None,
        }
        Some(next)
    }

    /// A call to `to` (bit 0: Thumb), back to `after`.
    fn goes(&mut self, to: u32, after: u32, calls: &dyn Fn(u32, &[u32; 4]) -> Call) -> Option<u32> {
        let args = [self.r[0], self.r[1], self.r[2], self.r[3]];
        match calls(to & !1, &args) {
            Call::Answer(v) => {
                self.r[0] = v;
                Some(after)
            }
            // (ARM code is not run)
            Call::Run if to & 1 == 1 => {
                self.r[14] = after | 1;
                Some(to & !1)
            }
            Call::Run => None,
        }
    }
}
