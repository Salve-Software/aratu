//! How an instruction or a value refers to something, in the words of both kinds of object files.

use object::elf::{
    R_AARCH64_ABS64, R_AARCH64_ADD_ABS_LO12_NC, R_AARCH64_ADR_GOT_PAGE, R_AARCH64_ADR_PREL_LO21,
    R_AARCH64_ADR_PREL_PG_HI21, R_AARCH64_ADR_PREL_PG_HI21_NC, R_AARCH64_CALL26, R_AARCH64_JUMP26,
    R_AARCH64_LD_PREL_LO19, R_AARCH64_LD64_GOT_LO12_NC, R_AARCH64_LDST8_ABS_LO12_NC,
    R_AARCH64_LDST16_ABS_LO12_NC, R_AARCH64_LDST32_ABS_LO12_NC, R_AARCH64_LDST64_ABS_LO12_NC,
    R_AARCH64_LDST128_ABS_LO12_NC, R_AARCH64_NONE, R_AARCH64_PLT32, R_AARCH64_PREL32,
    R_AARCH64_TLSDESC_ADD_LO12, R_AARCH64_TLSDESC_ADR_PAGE21, R_AARCH64_TLSDESC_CALL,
    R_AARCH64_TLSDESC_LD64_LO12, R_AARCH64_TLSLE_ADD_TPREL_HI12, R_AARCH64_TLSLE_ADD_TPREL_LO12,
    R_AARCH64_TLSLE_ADD_TPREL_LO12_NC,
};
use object::macho::{
    ARM64_RELOC_BRANCH26, ARM64_RELOC_GOT_LOAD_PAGE21, ARM64_RELOC_GOT_LOAD_PAGEOFF12,
    ARM64_RELOC_PAGE21, ARM64_RELOC_PAGEOFF12, ARM64_RELOC_TLVP_LOAD_PAGE21,
    ARM64_RELOC_TLVP_LOAD_PAGEOFF12, ARM64_RELOC_UNSIGNED,
};
use object::{Relocation, RelocationFlags};

use crate::Way;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Sort {
    Whole,
    Page,
    InPage,
    PageOfPlace,
    InPageOfPlace,
    Pointer,
    Apart,
    OfThread(Part),
    Unknown,
}

// On Linux some instructions together find a value of a thread, each with a part of how far it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Part {
    High,
    Low,
    MoveHigh,
    MoveLow,
    Nothing,
}

pub(super) fn sort_of(relocation: &Relocation) -> Option<Sort> {
    let sort = match relocation.flags() {
        _ if relocation.subtractor().is_some() => Sort::Unknown,
        RelocationFlags::MachO {
            r_type, r_length, ..
        } => match r_type {
            ARM64_RELOC_BRANCH26 => Sort::Whole,
            ARM64_RELOC_PAGE21 => Sort::Page,
            ARM64_RELOC_PAGEOFF12 => Sort::InPage,
            ARM64_RELOC_GOT_LOAD_PAGE21 | ARM64_RELOC_TLVP_LOAD_PAGE21 => Sort::PageOfPlace,
            ARM64_RELOC_GOT_LOAD_PAGEOFF12 | ARM64_RELOC_TLVP_LOAD_PAGEOFF12 => Sort::InPageOfPlace,
            ARM64_RELOC_UNSIGNED if r_length == 3 => Sort::Pointer,
            _ => Sort::Unknown,
        },
        RelocationFlags::Elf { r_type } => match r_type {
            R_AARCH64_NONE => return None,
            R_AARCH64_CALL26
            | R_AARCH64_JUMP26
            | R_AARCH64_ADR_PREL_LO21
            | R_AARCH64_LD_PREL_LO19 => Sort::Whole,
            R_AARCH64_ADR_PREL_PG_HI21 | R_AARCH64_ADR_PREL_PG_HI21_NC => Sort::Page,
            R_AARCH64_ADD_ABS_LO12_NC
            | R_AARCH64_LDST8_ABS_LO12_NC
            | R_AARCH64_LDST16_ABS_LO12_NC
            | R_AARCH64_LDST32_ABS_LO12_NC
            | R_AARCH64_LDST64_ABS_LO12_NC
            | R_AARCH64_LDST128_ABS_LO12_NC => Sort::InPage,
            R_AARCH64_ADR_GOT_PAGE => Sort::PageOfPlace,
            R_AARCH64_LD64_GOT_LO12_NC => Sort::InPageOfPlace,
            R_AARCH64_ABS64 => Sort::Pointer,
            R_AARCH64_PREL32 | R_AARCH64_PLT32 => Sort::Apart,
            R_AARCH64_TLSLE_ADD_TPREL_HI12 => Sort::OfThread(Part::High),
            R_AARCH64_TLSLE_ADD_TPREL_LO12 | R_AARCH64_TLSLE_ADD_TPREL_LO12_NC => {
                Sort::OfThread(Part::Low)
            }
            R_AARCH64_TLSDESC_ADR_PAGE21 => Sort::OfThread(Part::MoveHigh),
            R_AARCH64_TLSDESC_LD64_LO12 => Sort::OfThread(Part::MoveLow),
            R_AARCH64_TLSDESC_ADD_LO12 | R_AARCH64_TLSDESC_CALL => Sort::OfThread(Part::Nothing),
            _ => Sort::Unknown,
        },
        _ => Sort::Unknown,
    };
    Some(sort)
}

impl Sort {
    pub(super) fn number(self) -> u32 {
        match self {
            Self::Whole => 1,
            Self::Page => 2,
            Self::InPage => 3,
            Self::PageOfPlace => 4,
            Self::InPageOfPlace => 5,
            Self::Pointer => 6,
            Self::Apart => 7,
            Self::Unknown => 8,
            Self::OfThread(part) => 9 + part as u32,
        }
    }

    pub(super) fn is_of_place(self) -> bool {
        matches!(self, Self::PageOfPlace | Self::InPageOfPlace)
    }

    pub(super) fn way(self) -> Option<Way> {
        match self {
            Self::Whole => Some(Way::Whole),
            Self::Page | Self::PageOfPlace => Some(Way::Page),
            Self::InPage | Self::InPageOfPlace => Some(Way::InPage),
            _ => None,
        }
    }

    // The part of an instruction that is no address. What the linker may write anew as a whole is none.
    pub(super) fn kept_by_linker(self) -> u32 {
        match self {
            Self::Whole => 0xfc00_0000,
            Self::Page | Self::PageOfPlace => 0x9f00_001f,
            Self::InPage | Self::InPageOfPlace => 0xffc0_03ff,
            _ => u32::MAX,
        }
    }
}

impl Part {
    pub(super) fn written_into(self, word: u32, away: u64) -> u32 {
        const MOVE_HIGH: u32 = 0xd2a0_0000;
        const MOVE_LOW: u32 = 0xf280_0000;
        const NOTHING: u32 = 0xd503_201f;
        let away = away as u32;
        match self {
            Self::High => word | (away >> 12 & 0xfff) << 10,
            Self::Low => word | (away & 0xfff) << 10,
            Self::MoveHigh => MOVE_HIGH | (away >> 16) << 5,
            Self::MoveLow => MOVE_LOW | (away & 0xffff) << 5,
            Self::Nothing => NOTHING,
        }
    }
}
