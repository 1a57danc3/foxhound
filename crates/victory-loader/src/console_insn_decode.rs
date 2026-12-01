//! Instructions of the console's CPU (an AMD Zen 2) that a PC's CPU may lack: the title raises
//! STATUS_ILLEGAL_INSTRUCTION on them (on any Intel CPU: CLZERO, RDPRU, MONITORX / MWAITX and
//! SSE4a's EXTRQ / INSERTQ, which are AMD's; on Intel CPUs before Ice Lake / Alder Lake: CLWB,
//! RDPID). [`decode`] tells which one is at an address; `console_insn` emulates it.
//!
//! Written for this project from the instruction encodings in AMD's "AMD64 Architecture
//! Programmer's Manual" (volumes 3 and 4: CLZERO, RDPRU, MONITORX, MWAITX, EXTRQ, INSERTQ) and
//! Intel's "Intel 64 and IA-32 Architectures Software Developer's Manual" (volume 2: CLWB,
//! RDPID, the legacy, REX and ModRM/SIB encodings), with the behaviour the tests below fix.

/// A console-only instruction at the faulting address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleOnly {
    /// `clwb m8`: write a cache line back; nothing to do, the PC's memory is coherent.
    Clwb,
    /// `clzero`: zero the 64-byte cache line at rAX.
    Clzero,
    /// The loop `clzero; add rax, 0x40; cmp rax, <reg>; jb back`: zero `[rax, reg)` by lines.
    ClzeroLoop { end_reg: u8 },
    /// `rdpru`: ECX 0 (MPERF) or 1 (APERF) into EDX:EAX.
    Rdpru,
    /// `monitorx` / `mwaitx`: a wait, which the emulation skips.
    Monitorx,
    Mwaitx,
    /// `rdpid r64`: the processor's number into the register (numbered as in CONTEXT: rax, rcx,
    /// rdx, rbx, rsp, rbp, rsi, rdi, r8..r15).
    Rdpid(u8),
    /// SSE4a `extrq xmm, imm8, imm8` (`src` None: length and index from the immediates) or
    /// `extrq xmm1, xmm2` (`src` Some: from xmm2's bits 5:0 and 13:8): a bit field of the low
    /// quadword, moved down and zero-extended. XMM numbers 0..15.
    Extrq { dst: u8, src: Option<u8>, len: u8, idx: u8 },
    /// SSE4a `insertq xmm1, xmm2, imm8, imm8` or `insertq xmm1, xmm2` (`reg`: length and index
    /// from xmm2's bits 69:64 and 77:72): xmm2's low bits put into a bit field of xmm1's low
    /// quadword.
    Insertq { dst: u8, src: u8, reg: bool, len: u8, idx: u8 },
    /// `ud2`: the title's own trap (not emulated).
    Ud2,
}

/// The bits of an SSE4a field length (six bits; 0 means 64).
fn bits_of(len: u8) -> u32 {
    match u32::from(len & 0x3f) {
        0 => 64,
        n => n,
    }
}

/// `n` low bits set (n up to 64).
fn low_bits(n: u32) -> u64 {
    if n >= 64 { u64::MAX } else { (1u64 << n) - 1 }
}

/// EXTRQ on a quadword: `len` bits from bit `idx`, at bit 0, zero-extended. (A field reaching
/// past bit 63 is undefined in AMD's manual; here it is what the shift gives.)
pub fn extrq(v: u64, len: u8, idx: u8) -> u64 {
    let from = u32::from(idx & 0x3f);
    (v >> from) & low_bits(bits_of(len))
}

/// INSERTQ on a quadword: `src`'s low `len` bits put into `dst` from bit `idx`; the other bits of
/// `dst` stay.
pub fn insertq(dst: u64, src: u64, len: u8, idx: u8) -> u64 {
    let at = u32::from(idx & 0x3f);
    let field = low_bits(bits_of(len)) << at;
    (dst & !field) | ((src << at) & field)
}

/// The prefixes in front of an opcode: whether 66 is there, the last of F2 and F3 (0 for
/// neither), the REX byte right before the opcode (0 for none), and where the opcode starts. A
/// REX followed by another prefix counts for nothing, as on the CPU.
struct Prefixes {
    operand: bool,
    rep: u8,
    rex: u8,
    at: usize,
}

/// Whether `b` is a legacy prefix.
fn legacy(b: u8) -> bool {
    matches!(b, 0x66 | 0xf2 | 0xf3 | 0x67 | 0x2e | 0x36 | 0x3e | 0x26 | 0x64 | 0x65 | 0xf0)
}

fn prefixes(code: &[u8]) -> Prefixes {
    let mut p = Prefixes { operand: false, rep: 0, rex: 0, at: 0 };
    while let Some(&b) = code.get(p.at) {
        if legacy(b) {
            match b {
                0x66 => p.operand = true,
                0xf2 | 0xf3 => p.rep = b,
                _ => {}
            }
            p.rex = 0;
            p.at += 1;
        } else if (0x40..=0x4f).contains(&b) {
            p.rex = b;
            p.at += 1;
            if !code.get(p.at).is_some_and(|&n| legacy(n)) {
                return p;
            }
        } else {
            return p;
        }
    }
    p
}

/// The bytes a ModRM byte at `at` with a memory operand takes with what follows it (SIB and
/// displacement), counting the ModRM byte; `None` for a register operand or too few bytes.
fn memory_operand(code: &[u8], at: usize) -> Option<usize> {
    let modrm = *code.get(at)?;
    let (mode, rm) = (modrm >> 6, modrm & 7);
    if mode == 3 {
        return None;
    }
    let mut len = 1;
    if rm == 4 {
        let sib = *code.get(at + 1)?;
        len += 1;
        if mode == 0 && sib & 7 == 5 {
            len += 4;
        }
    } else if mode == 0 && rm == 5 {
        len += 4;
    }
    len += match mode {
        1 => 1,
        2 => 4,
        _ => 0,
    };
    (code.len() >= at + len).then_some(len)
}

/// The console-only instruction at the start of `code` and its length in bytes, if it is one.
pub fn decode(code: &[u8]) -> Option<(ConsoleOnly, usize)> {
    let p = prefixes(code);
    let at = p.at;
    let rest = code.get(at..)?;
    let rex_r = if p.rex & 4 != 0 { 8 } else { 0 };
    let rex_b = if p.rex & 1 != 0 { 8 } else { 0 };
    match *rest {
        [0x0f, 0x01, 0xfc, ref tail @ ..] => {
            // The title's zeroing loop as compiled: a CLZERO with no prefix, `add rax, 0x40`,
            // `cmp rax, r64` (39 /r with REX.W, rax the first operand), `jb` back to the CLZERO.
            if at == 0
                && let [0x48, 0x83, 0xc0, 0x40, rex @ (0x48 | 0x4c), 0x39, modrm, 0x72, 0xf4, ..] = *tail
                && modrm & 0xc7 == 0xc0
            {
                let end_reg = ((modrm >> 3) & 7) + if rex == 0x4c { 8 } else { 0 };
                return Some((ConsoleOnly::ClzeroLoop { end_reg }, 12));
            }
            Some((ConsoleOnly::Clzero, at + 3))
        }
        [0x0f, 0x01, 0xfd, ..] => Some((ConsoleOnly::Rdpru, at + 3)),
        [0x0f, 0x01, 0xfa, ..] => Some((ConsoleOnly::Monitorx, at + 3)),
        [0x0f, 0x01, 0xfb, ..] => Some((ConsoleOnly::Mwaitx, at + 3)),
        [0x0f, 0x0b, ..] => Some((ConsoleOnly::Ud2, at + 2)),
        // CLWB: 66 0F AE /6 with a memory operand.
        [0x0f, 0xae, modrm, ..] if p.operand && p.rep == 0 && (modrm >> 3) & 7 == 6 => {
            let len = memory_operand(code, at + 2)?;
            Some((ConsoleOnly::Clwb, at + 2 + len))
        }
        // RDPID: F3 0F C7 /7 with a register operand.
        [0x0f, 0xc7, modrm, ..] if p.rep == 0xf3 && modrm >> 6 == 3 && (modrm >> 3) & 7 == 7 => {
            Some((ConsoleOnly::Rdpid((modrm & 7) + rex_b), at + 3))
        }
        // SSE4a: 0F 78 and 0F 79 with register operands. The last of F2 / F3 picks INSERTQ (F2)
        // or nothing (F3: undefined); with neither, 66 picks EXTRQ (with no prefix at all 0F 78
        // is VMREAD).
        [0x0f, op @ (0x78 | 0x79), modrm, ..] if modrm >> 6 == 3 => {
            let (reg, rm) = (((modrm >> 3) & 7) + rex_r, (modrm & 7) + rex_b);
            let imm = |k: usize| code.get(at + 3 + k).copied();
            match (p.rep, op) {
                (0xf2, 0x78) => Some((ConsoleOnly::Insertq { dst: reg, src: rm, reg: false, len: imm(0)?, idx: imm(1)? }, at + 5)),
                (0xf2, _) => Some((ConsoleOnly::Insertq { dst: reg, src: rm, reg: true, len: 0, idx: 0 }, at + 3)),
                (0xf3, _) => None,
                (_, 0x78) if p.operand && (modrm >> 3) & 7 == 0 => {
                    Some((ConsoleOnly::Extrq { dst: rm, src: None, len: imm(0)?, idx: imm(1)? }, at + 5))
                }
                (_, 0x79) if p.operand => Some((ConsoleOnly::Extrq { dst: reg, src: Some(rm), len: 0, idx: 0 }, at + 3)),
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EXTRQ / INSERTQ as AMD's manual gives them: a length of 0 is 64.
    #[test]
    fn sse4a_bit_fields() {
        assert_eq!(extrq(0x1234_5678_9ABC_DEF0, 8, 16), 0xBC);
        assert_eq!(extrq(0x1234_5678_9ABC_DEF0, 0, 0), 0x1234_5678_9ABC_DEF0);
        assert_eq!(extrq(0x8000_0000_0000_0000, 1, 63), 1);
        assert_eq!(insertq(0xFFFF_FFFF_FFFF_FFFF, 0xAB, 8, 8), 0xFFFF_FFFF_FFFF_ABFF);
        assert_eq!(insertq(0, 0x1FF, 4, 60), 0xF000_0000_0000_0000);
        assert_eq!(insertq(0x1111, 0xDEAD_BEEF_0000_0000, 0, 0), 0xDEAD_BEEF_0000_0000);
        for (v, len, idx) in [(0x0123_4567_89AB_CDEFu64, 12u8, 20u8), (u64::MAX, 63, 1), (0x55, 3, 0)] {
            assert_eq!(extrq(insertq(0, v, len, idx), len, idx), extrq(v, len, 0));
        }
    }

    #[test]
    fn decodes_the_console_only_instructions() {
        assert_eq!(decode(&[0x0F, 0x01, 0xFC]), Some((ConsoleOnly::Clzero, 3)));
        // A clzero loop against r10 (4C 39 D0 = cmp rax, r10) and against rdx (48 39 D0).
        assert_eq!(
            decode(&[0x0F, 0x01, 0xFC, 0x48, 0x83, 0xC0, 0x40, 0x4C, 0x39, 0xD0, 0x72, 0xF4]),
            Some((ConsoleOnly::ClzeroLoop { end_reg: 10 }, 12))
        );
        assert_eq!(
            decode(&[0x0F, 0x01, 0xFC, 0x48, 0x83, 0xC0, 0x40, 0x48, 0x39, 0xD0, 0x72, 0xF4]),
            Some((ConsoleOnly::ClzeroLoop { end_reg: 2 }, 12))
        );
        // The same loop after an address-size prefix: that one CLZERO alone.
        assert_eq!(decode(&[0x67, 0x0F, 0x01, 0xFC, 0x48, 0x83, 0xC0, 0x40, 0x48, 0x39, 0xD0, 0x72, 0xF4]), Some((ConsoleOnly::Clzero, 4)));
        assert_eq!(decode(&[0x0F, 0x01, 0xFD]), Some((ConsoleOnly::Rdpru, 3)));
        assert_eq!(decode(&[0x0F, 0x01, 0xFA]), Some((ConsoleOnly::Monitorx, 3)));
        assert_eq!(decode(&[0x0F, 0x01, 0xFB]), Some((ConsoleOnly::Mwaitx, 3)));
        assert_eq!(decode(&[0x0F, 0x0B]), Some((ConsoleOnly::Ud2, 2)));
        // clwb [rax]; [rcx+0x40]; [rsp+8]; [rip+disp32]; [r8]
        assert_eq!(decode(&[0x66, 0x0F, 0xAE, 0x30]), Some((ConsoleOnly::Clwb, 4)));
        assert_eq!(decode(&[0x66, 0x0F, 0xAE, 0x71, 0x40]), Some((ConsoleOnly::Clwb, 5)));
        assert_eq!(decode(&[0x66, 0x0F, 0xAE, 0x74, 0x24, 0x08]), Some((ConsoleOnly::Clwb, 6)));
        assert_eq!(decode(&[0x66, 0x0F, 0xAE, 0x35, 1, 2, 3, 4]), Some((ConsoleOnly::Clwb, 8)));
        assert_eq!(decode(&[0x66, 0x41, 0x0F, 0xAE, 0x30]), Some((ConsoleOnly::Clwb, 5)));
        // rdpid rax; rdpid r9
        assert_eq!(decode(&[0xF3, 0x0F, 0xC7, 0xF8]), Some((ConsoleOnly::Rdpid(0), 4)));
        assert_eq!(decode(&[0xF3, 0x41, 0x0F, 0xC7, 0xF9]), Some((ConsoleOnly::Rdpid(9), 5)));
        // SSE4a: insertq with its length and index bytes, and the register form; extrq both ways.
        assert_eq!(decode(&[0xF2, 0x0F, 0x78, 0xC1, 0x08, 0x10]), Some((ConsoleOnly::Insertq { dst: 0, src: 1, reg: false, len: 8, idx: 16 }, 6)));
        assert_eq!(decode(&[0xF2, 0x45, 0x0F, 0x79, 0xC1]), Some((ConsoleOnly::Insertq { dst: 8, src: 9, reg: true, len: 0, idx: 0 }, 5)));
        assert_eq!(decode(&[0x66, 0x0F, 0x78, 0xC2, 0x04, 0x08]), Some((ConsoleOnly::Extrq { dst: 2, src: None, len: 4, idx: 8 }, 6)));
        assert_eq!(decode(&[0x66, 0x0F, 0x79, 0xCA]), Some((ConsoleOnly::Extrq { dst: 1, src: Some(2), len: 0, idx: 0 }, 4)));
        assert_eq!(decode(&[0xF2, 0x0F, 0x78, 0xC1, 0x08]), None, "an immediate missing");
        assert_eq!(decode(&[0x0F, 0x78, 0xC1, 0x08, 0x10]), None, "VMREAD without a prefix is not SSE4a");
        // Prefixes as the CPU takes them: the last of F2 / F3 decides, 66 beside them does not.
        let insertq = Some((ConsoleOnly::Insertq { dst: 0, src: 1, reg: false, len: 16, idx: 16 }, 7));
        for code in [[0x66, 0xF2, 0x0F, 0x78, 0xC1, 0x10, 0x10], [0xF2, 0x66, 0x0F, 0x78, 0xC1, 0x10, 0x10], [0xF3, 0xF2, 0x0F, 0x78, 0xC1, 0x10, 0x10]] {
            assert_eq!(decode(&code), insertq, "{code:02x?}");
        }
        for code in [[0xF2, 0xF3, 0x0F, 0x78, 0xC1, 0x10, 0x10], [0xF3, 0x66, 0x0F, 0x78, 0xC1, 0x10, 0x10], [0x66, 0xF3, 0x0F, 0x78, 0xC0, 0x10, 0x10]] {
            assert_eq!(decode(&code), None, "undefined on the CPU: {code:02x?}");
        }
        // A REX before a legacy prefix counts for nothing.
        assert_eq!(decode(&[0x41, 0x66, 0x0F, 0x79, 0xCA]), Some((ConsoleOnly::Extrq { dst: 1, src: Some(2), len: 0, idx: 0 }, 5)));
        assert_eq!(decode(&[0x67, 0x0F, 0x01, 0xFC]), Some((ConsoleOnly::Clzero, 4)));
        // Not console-only: clflushopt (/7), xsaveopt (no 66), a plain mov, truncated bytes.
        assert_eq!(decode(&[0x66, 0x0F, 0xAE, 0x38]), None);
        assert_eq!(decode(&[0x0F, 0xAE, 0x30]), None);
        assert_eq!(decode(&[0x48, 0x8B, 0x01]), None);
        assert_eq!(decode(&[0x66, 0x0F, 0xAE, 0x74, 0x24]), None);
        assert_eq!(decode(&[0x0F]), None);
    }
}
