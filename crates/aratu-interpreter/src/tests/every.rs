//! Instructions to try: those of this program, those that the assembler knows, and all numbers in some of them.

use std::slice;

use super::calls;
use crate::vector::native;

unsafe extern "C" {
    static aratu_every: u32;
    static aratu_every_end: u32;
}

const N: u32 = 1 << 5;
const M: u32 = 2 << 16;
const D: u32 = 3;

pub(super) fn of_this_program() -> impl Iterator<Item = u32> {
    let own = |start: &u64| !native::all().contains(start);
    let all = calls::functions().keys().copied().filter(own);
    all.flat_map(|start| calls::words(start).iter().copied())
}

pub(super) fn for_vectors() -> impl Iterator<Item = u32> {
    let (from, to) = (&raw const aratu_every, &raw const aratu_every_end);
    // SAFETY: these are the ends of the instructions below.
    let all = unsafe { slice::from_raw_parts(from, to.offset_from(from) as usize) };
    all.iter().copied()
}

// `ld1` to `ld4` and `st1` to `st4`, of all lanes and of one, with an address that stays or moves on.
pub(super) fn for_lanes() -> impl Iterator<Item = u32> {
    const SHAPES: [u32; 7] = [0b0000, 0b0010, 0b0100, 0b0110, 0b0111, 0b1000, 0b1010];
    const IN_TURNS: [u32; 3] = [0b0000, 0b0100, 0b1000];
    let ways = [0, 1 << 23 | M, 1 << 23 | 31 << 16];
    let either = |bit: u32| [0, 1 << bit];
    let shapes = SHAPES.into_iter().flat_map(|shape| {
        let is_known = move |size: &u32| *size != 3 || !IN_TURNS.contains(&shape);
        let whole = (0..4).map(|size| 1 << 30 | size << 10);
        let half = (0..4).filter(is_known).map(|size| size << 10);
        whole
            .chain(half)
            .map(move |size| 0x0c00_0000 | size | shape << 12)
    });
    let ones = (0..16_u32).flat_map(|place| {
        let place = (place >> 3) << 30 | (place & 7) << 10;
        let bytes = Some(0);
        let pairs = (place & 1 << 10 == 0).then_some(1 << 14);
        let singles = (place & 3 << 10 == 0).then_some(2 << 14);
        let doubles = (place & 7 << 10 == 1 << 10).then_some(2 << 14);
        let sizes = [bytes, pairs, singles, doubles].into_iter().flatten();
        sizes.map(move |size| 0x0d00_0000 | place | size)
    });
    let of_one = ones.chain((0..8).map(|size| 0x0d40_c000 | (size >> 2) << 30 | (size & 3) << 10));
    let together = move |word| {
        either(13)
            .into_iter()
            .flat_map(move |two| either(21).map(|one| word | one | two))
    };
    let all = shapes.chain(of_one.flat_map(together));
    all.flat_map(move |word| either(22).map(|load| word | load))
        .flat_map(move |word| ways.map(|way| word | way | N | D))
}

// The interpreter does these by itself, so each number is tried.
pub(super) fn with_numbers_for_vectors() -> impl Iterator<Item = u32> {
    let halves =
        || (0..2_u32).flat_map(|whole| (0..2_u32).map(move |variant| whole << 30 | variant << 29));
    let shifts = (0..2_u32).flat_map(move |one| {
        halves()
            .filter(move |half| one == 0 || half >> 30 == 1)
            .flat_map(move |half| {
                (8..128_u32).flat_map(move |number| {
                    (0..32_u32).map(move |kind| {
                        0x0f00_0400 | one << 28 | half | number << 16 | kind << 11 | N | D
                    })
                })
            })
    });
    let constants = halves().flat_map(|half| {
        [0_u32, 1, 0x55, 0x70, 0x80, 0xc3, 0xff]
            .into_iter()
            .flat_map(move |number| {
                let number = number >> 5 << 16 | (number & 31) << 5;
                (0..16_u32).map(move |kind| 0x0f00_0400 | half | number | kind << 12 | D)
            })
    });
    let lanes = halves().flat_map(|half| {
        (1..32_u32).flat_map(move |place| {
            (0..16_u32).map(move |kind| 0x0e00_0400 | half | place << 16 | kind << 11 | N | D)
        })
    });
    let single_lanes = (1..32_u32).map(|place| 0x5e00_0400 | place << 16 | N | D);
    let elements = (0..2_u32).flat_map(move |one| {
        halves()
            .filter(move |half| one == 0 || half >> 30 == 1)
            .flat_map(move |half| {
                (0..64_u32).flat_map(move |place| {
                    let place = (place >> 4) << 22 | (place >> 2 & 3) << 20 | (place & 1) << 11;
                    (0..16_u32).map(move |kind| {
                        0x0f00_0000 | one << 28 | half | place | kind << 12 | M | N | D
                    })
                })
            })
    });
    let middles = [0, 1 << 30]
        .into_iter()
        .flat_map(|half| (0..16_u32).map(move |by| 0x2e00_0000 | half | by << 11 | M | N | D));
    let tables = [0, 1 << 30].into_iter().flat_map(|half| {
        (0..8_u32).map(move |kind| 0x0e00_0000 | half | kind << 12 | 9 << 16 | N | D)
    });
    let fixed = (0..64_u32).flat_map(|scale| {
        [0x0002_0000, 0x0003_0000, 0x0018_0000, 0x0019_0000]
            .into_iter()
            .flat_map(move |how| {
                [0x1e00_0000_u32, 0x1e40_0000, 0x9e00_0000, 0x9e40_0000]
                    .into_iter()
                    .filter(move |kind| kind >> 31 == 1 || scale >= 32)
                    .map(move |kind| kind | how | scale << 10 | N | D)
            })
    });
    let numbers = (0..256_u32)
        .flat_map(|number| [0x1e20_1000, 0x1e60_1000].map(|kind| kind | number << 13 | D));
    shifts
        .chain(constants)
        .chain(lanes)
        .chain(single_lanes)
        .chain(elements)
        .chain(middles)
        .chain(tables)
        .chain(fixed)
        .chain(numbers)
}

macro_rules! place {
    ($name:literal) => {
        concat!(
            ".globl _", $name, "\n_", $name, ":\n", ".globl ", $name, "\n", $name, ":"
        )
    };
}

std::arch::global_asm!(
    ".text",
    ".p2align 2",
    place!("aratu_every"),
    ".irp name, add, sub, cmeq, cmge, cmgt, cmhi, cmhs, cmtst, sshl, ushl, srshl, urshl, sqshl, uqshl, sqrshl, uqrshl, sqadd, uqadd, sqsub, uqsub, addp, zip1, zip2, uzp1, uzp2, trn1, trn2",
    ".irp t, 8b, 16b, 4h, 8h, 2s, 4s, 2d",
    "\\name v3.\\t, v1.\\t, v2.\\t",
    ".endr",
    ".endr",
    ".irp name, shadd, uhadd, srhadd, urhadd, shsub, uhsub, smax, umax, smin, umin, sabd, uabd, saba, uaba, mla, mls, mul, smaxp, umaxp, sminp, uminp",
    ".irp t, 8b, 16b, 4h, 8h, 2s, 4s",
    "\\name v3.\\t, v1.\\t, v2.\\t",
    ".endr",
    ".endr",
    ".irp name, and, orr, eor, bic, orn, bsl, bit, bif, pmul",
    ".irp t, 8b, 16b",
    "\\name v3.\\t, v1.\\t, v2.\\t",
    ".endr",
    ".endr",
    ".irp name, sqdmulh, sqrdmulh",
    ".irp t, 4h, 8h, 2s, 4s",
    "\\name v3.\\t, v1.\\t, v2.\\t",
    ".endr",
    ".endr",
    ".irp name, fadd, fsub, fmul, fdiv, fmax, fmin, fmaxnm, fminnm, fabd, fmla, fmls, fmulx, fcmeq, fcmge, fcmgt, facge, facgt, frecps, frsqrts, faddp, fmaxp, fminp, fmaxnmp, fminnmp",
    ".irp t, 2s, 4s, 2d",
    "\\name v3.\\t, v1.\\t, v2.\\t",
    ".endr",
    ".endr",
    ".irp name, abs, neg, sqabs, sqneg, suqadd, usqadd",
    ".irp t, 8b, 16b, 4h, 8h, 2s, 4s, 2d",
    "\\name v3.\\t, v1.\\t",
    ".endr",
    ".endr",
    ".irp name, cmeq, cmge, cmgt, cmle, cmlt",
    ".irp t, 8b, 16b, 4h, 8h, 2s, 4s, 2d",
    "\\name v3.\\t, v1.\\t, #0",
    ".endr",
    ".endr",
    ".irp name, cls, clz, rev64",
    ".irp t, 8b, 16b, 4h, 8h, 2s, 4s",
    "\\name v3.\\t, v1.\\t",
    ".endr",
    ".endr",
    ".irp name, cnt, mvn, rbit, rev16",
    ".irp t, 8b, 16b",
    "\\name v3.\\t, v1.\\t",
    ".endr",
    ".endr",
    ".irp t, 8b, 16b, 4h, 8h",
    "rev32 v3.\\t, v1.\\t",
    ".endr",
    ".irp name, saddlp, uaddlp, sadalp, uadalp",
    "\\name v3.4h, v1.8b",
    "\\name v3.8h, v1.16b",
    "\\name v3.2s, v1.4h",
    "\\name v3.4s, v1.8h",
    "\\name v3.1d, v1.2s",
    "\\name v3.2d, v1.4s",
    ".endr",
    ".irp name, xtn, sqxtn, uqxtn, sqxtun",
    "\\name v3.8b, v1.8h",
    "\\name v3.4h, v1.4s",
    "\\name v3.2s, v1.2d",
    "\\name\\()2 v3.16b, v1.8h",
    "\\name\\()2 v3.8h, v1.4s",
    "\\name\\()2 v3.4s, v1.2d",
    ".endr",
    "shll v3.8h, v1.8b, #8",
    "shll v3.4s, v1.4h, #16",
    "shll v3.2d, v1.2s, #32",
    "shll2 v3.8h, v1.16b, #8",
    "shll2 v3.4s, v1.8h, #16",
    "shll2 v3.2d, v1.4s, #32",
    ".irp name, fabs, fneg, fsqrt, frinta, frinti, frintm, frintn, frintp, frintx, frintz, frecpe, frsqrte, scvtf, ucvtf, fcvtas, fcvtau, fcvtms, fcvtmu, fcvtns, fcvtnu, fcvtps, fcvtpu, fcvtzs, fcvtzu",
    ".irp t, 2s, 4s, 2d",
    "\\name v3.\\t, v1.\\t",
    ".endr",
    ".endr",
    ".irp name, fcmeq, fcmge, fcmgt, fcmle, fcmlt",
    ".irp t, 2s, 4s, 2d",
    "\\name v3.\\t, v1.\\t, #0.0",
    ".endr",
    ".endr",
    "fcvtl v3.4s, v1.4h",
    "fcvtl2 v3.4s, v1.8h",
    "fcvtl v3.2d, v1.2s",
    "fcvtl2 v3.2d, v1.4s",
    "fcvtn v3.4h, v1.4s",
    "fcvtn2 v3.8h, v1.4s",
    "fcvtn v3.2s, v1.2d",
    "fcvtn2 v3.4s, v1.2d",
    "fcvtxn v3.2s, v1.2d",
    "fcvtxn2 v3.4s, v1.2d",
    "urecpe v3.4s, v1.4s",
    "ursqrte v3.4s, v1.4s",
    ".irp name, addv, smaxv, umaxv, sminv, uminv",
    "\\name b3, v1.8b",
    "\\name b3, v1.16b",
    "\\name h3, v1.4h",
    "\\name h3, v1.8h",
    "\\name s3, v1.4s",
    ".endr",
    ".irp name, saddlv, uaddlv",
    "\\name h3, v1.8b",
    "\\name h3, v1.16b",
    "\\name s3, v1.4h",
    "\\name s3, v1.8h",
    "\\name d3, v1.4s",
    ".endr",
    ".irp name, fmaxv, fminv, fmaxnmv, fminnmv",
    "\\name s3, v1.4s",
    ".endr",
    ".irp name, saddl, uaddl, ssubl, usubl, sabdl, uabdl, sabal, uabal, smull, umull, smlal, umlal, smlsl, umlsl",
    "\\name v3.8h, v1.8b, v2.8b",
    "\\name v3.4s, v1.4h, v2.4h",
    "\\name v3.2d, v1.2s, v2.2s",
    "\\name\\()2 v3.8h, v1.16b, v2.16b",
    "\\name\\()2 v3.4s, v1.8h, v2.8h",
    "\\name\\()2 v3.2d, v1.4s, v2.4s",
    ".endr",
    ".irp name, saddw, uaddw, ssubw, usubw",
    "\\name v3.8h, v1.8h, v2.8b",
    "\\name v3.4s, v1.4s, v2.4h",
    "\\name v3.2d, v1.2d, v2.2s",
    "\\name\\()2 v3.8h, v1.8h, v2.16b",
    "\\name\\()2 v3.4s, v1.4s, v2.8h",
    "\\name\\()2 v3.2d, v1.2d, v2.4s",
    ".endr",
    ".irp name, addhn, raddhn, subhn, rsubhn",
    "\\name v3.8b, v1.8h, v2.8h",
    "\\name v3.4h, v1.4s, v2.4s",
    "\\name v3.2s, v1.2d, v2.2d",
    "\\name\\()2 v3.16b, v1.8h, v2.8h",
    "\\name\\()2 v3.8h, v1.4s, v2.4s",
    "\\name\\()2 v3.4s, v1.2d, v2.2d",
    ".endr",
    ".irp name, sqdmull, sqdmlal, sqdmlsl",
    "\\name v3.4s, v1.4h, v2.4h",
    "\\name v3.2d, v1.2s, v2.2s",
    "\\name\\()2 v3.4s, v1.8h, v2.8h",
    "\\name\\()2 v3.2d, v1.4s, v2.4s",
    "\\name s3, h1, h2",
    "\\name d3, s1, s2",
    ".endr",
    "pmull v3.8h, v1.8b, v2.8b",
    "pmull2 v3.8h, v1.16b, v2.16b",
    ".irp name, add, sub, cmeq, cmge, cmgt, cmhi, cmhs, cmtst, sshl, ushl, srshl, urshl",
    "\\name d3, d1, d2",
    ".endr",
    ".irp name, sqadd, uqadd, sqsub, uqsub, sqshl, uqshl, sqrshl, uqrshl",
    "\\name b3, b1, b2",
    "\\name h3, h1, h2",
    "\\name s3, s1, s2",
    "\\name d3, d1, d2",
    ".endr",
    ".irp name, sqdmulh, sqrdmulh",
    "\\name h3, h1, h2",
    "\\name s3, s1, s2",
    ".endr",
    ".irp name, fabd, fmulx, fcmeq, fcmge, fcmgt, facge, facgt, frecps, frsqrts, fadd, fsub, fmul, fdiv, fmax, fmin, fmaxnm, fminnm, fnmul",
    "\\name s3, s1, s2",
    "\\name d3, d1, d2",
    ".endr",
    ".irp name, fmadd, fmsub, fnmadd, fnmsub",
    "\\name s3, s1, s2, s4",
    "\\name d3, d1, d2, d4",
    ".endr",
    ".irp name, fcmeq, fcmge, fcmgt, fcmle, fcmlt",
    "\\name s3, s1, #0.0",
    "\\name d3, d1, #0.0",
    ".endr",
    ".irp name, cmeq, cmge, cmgt, cmle, cmlt",
    "\\name d3, d1, #0",
    ".endr",
    ".irp name, abs, neg",
    "\\name d3, d1",
    ".endr",
    ".irp name, sqabs, sqneg, suqadd, usqadd",
    "\\name b3, b1",
    "\\name h3, h1",
    "\\name s3, s1",
    "\\name d3, d1",
    ".endr",
    ".irp name, sqxtn, uqxtn, sqxtun",
    "\\name b3, h1",
    "\\name h3, s1",
    "\\name s3, d1",
    ".endr",
    ".irp name, fmov, fabs, fneg, fsqrt, frinta, frinti, frintm, frintn, frintp, frintx, frintz, frecpe, frecpx, frsqrte, scvtf, ucvtf, fcvtas, fcvtau, fcvtms, fcvtmu, fcvtns, fcvtnu, fcvtps, fcvtpu, fcvtzs, fcvtzu",
    "\\name s3, s1",
    "\\name d3, d1",
    ".endr",
    "fcvt d3, s1",
    "fcvt s3, d1",
    "fcvt h3, s1",
    "fcvt h3, d1",
    "fcvt s3, h1",
    "fcvt d3, h1",
    "fcvtxn s3, d1",
    "addp d3, v1.2d",
    ".irp name, faddp, fmaxp, fminp, fmaxnmp, fminnmp",
    "\\name s3, v1.2s",
    "\\name d3, v1.2d",
    ".endr",
    ".irp name, fcvtas, fcvtau, fcvtms, fcvtmu, fcvtns, fcvtnu, fcvtps, fcvtpu, fcvtzs, fcvtzu",
    "\\name w3, s1",
    "\\name x3, s1",
    "\\name w3, d1",
    "\\name x3, d1",
    ".endr",
    ".irp name, scvtf, ucvtf",
    "\\name s3, w1",
    "\\name s3, x1",
    "\\name d3, w1",
    "\\name d3, x1",
    "\\name d3, xzr",
    ".endr",
    "fmov w3, s1",
    "fmov s3, w1",
    "fmov s3, wzr",
    "fmov x3, d1",
    "fmov d3, x1",
    "fmov x3, v1.d[1]",
    "fmov v3.d[1], x1",
    ".irp name, fcmp, fcmpe",
    "\\name s1, s2",
    "\\name d1, d2",
    "\\name s1, #0.0",
    "\\name d1, #0.0",
    ".endr",
    ".irp condition, eq, ne, hs, lo, mi, pl, vs, vc, hi, ls, ge, lt, gt, le, al",
    "fccmp s1, s2, #5, \\condition",
    "fccmpe d1, d2, #10, \\condition",
    "fcsel s3, s1, s2, \\condition",
    "fcsel d3, d1, d2, \\condition",
    ".endr",
    "mrs x3, nzcv",
    "msr nzcv, x1",
    "msr nzcv, xzr",
    ".irp word, 0x0ef8f823, 0x4ef8f823, 0x2ef8f823, 0x6ef8f823",
    ".inst \\word",
    ".endr",
    place!("aratu_every_end"),
);
