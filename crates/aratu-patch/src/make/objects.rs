//! Object files as functions and data.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use object::macho::{S_4BYTE_LITERALS, S_8BYTE_LITERALS, S_16BYTE_LITERALS};
use object::read::archive::ArchiveFile;
use object::{
    BinaryFormat, File, Object, ObjectSection, ObjectSymbol, Relocation, RelocationTarget, Section,
    SectionFlags, SectionIndex, SectionKind, SymbolKind,
};

use super::Impossible;
use super::atoms::{Atom, Atoms, Kind, Reference, Target};
use super::relocations::{Sort, sort_of};

const POINTER: usize = 8;

// An archive of Rust also has a file with what the compiler knows of it.
pub(super) fn read<'a>(files: &[&'a [u8]]) -> Result<Atoms<'a>, Impossible> {
    let mut reader = Reader::default();
    for file in files {
        let Ok(archive) = ArchiveFile::parse(*file) else {
            reader.add(&File::parse(*file)?)?;
            continue;
        };
        for member in archive.members() {
            if let Ok(object) = File::parse(member?.data(*file)?) {
                reader.add(&object)?;
            }
        }
    }
    let mut atoms = reader.atoms;
    for name in reader.told_twice {
        atoms.named.remove(name);
    }
    atoms.find_names();
    atoms.split_tables();
    Ok(atoms)
}

#[derive(Default)]
struct Reader<'a> {
    atoms: Atoms<'a>,
    is_known_everywhere: HashSet<&'a str>,
    told_twice: HashSet<&'a str>,
}

type Places = HashMap<SectionIndex, (Vec<u64>, usize)>;

impl<'a> Reader<'a> {
    fn add(&mut self, file: &File<'a>) -> Result<(), Impossible> {
        let mut symbols: HashMap<SectionIndex, Vec<u64>> = HashMap::new();
        for symbol in file.symbols().filter(is_a_place) {
            if let Some(index) = symbol.section_index() {
                let start = file.section_by_index(index)?.address();
                let at = symbol.address().wrapping_sub(start);
                symbols.entry(index).or_default().push(at);
            }
        }
        let mut places = Places::new();
        for section in file.sections() {
            let Some((kind, is_for_system)) = kind_of(&section)? else {
                continue;
            };
            let of_section = symbols.remove(&section.index()).unwrap_or_default();
            let first = self.atoms.all.len();
            let may_have_tables = kind == Kind::Constant && may_have_tables(section.name()?);
            let starts = starts_in(&section, &of_section)?;
            places.insert(section.index(), (starts.clone(), first));
            let content = section.data()?;
            let ends = starts.iter().skip(1).copied().chain([section.size()]);
            for (start, end) in starts.iter().copied().zip(ends) {
                let part = |at: u64| (at as usize).min(content.len());
                self.atoms.all.push(Atom {
                    names: Vec::new(),
                    kind,
                    section: section.name()?,
                    is_for_system,
                    has_tables: may_have_tables && !of_section.contains(&start),
                    content: Cow::Borrowed(&content[part(start)..part(end)]),
                    size: end - start,
                    alignment: section.align().max(1),
                    inside: start,
                    references: Vec::new(),
                });
            }
        }
        self.name_all(file, &places)?;
        for section in file.sections() {
            if let Some((starts, first)) = places.get(&section.index()) {
                self.add_references(file, &section, &places)?;
                for atom in &mut self.atoms.all[*first..first + starts.len()] {
                    atom.references.sort_by_key(|reference| reference.at);
                }
            }
        }
        Ok(())
    }

    fn name_all(&mut self, file: &File<'a>, places: &Places) -> Result<(), Impossible> {
        let is_apple = file.format() == BinaryFormat::MachO;
        for symbol in file.symbols().filter(is_a_place) {
            let Some(index) = symbol.section_index() else {
                continue;
            };
            let at = symbol.address() - file.section_by_index(index)?.address();
            let Some((number, 0)) = find(places, index, at) else {
                continue;
            };
            let name = symbol.name()?;
            if is_apple && !name.starts_with('_') {
                continue;
            }
            let atom = &mut self.atoms.all[number];
            atom.names.push(name);
            if (1..atom.size).contains(&symbol.size()) && atom.kind == Kind::Variable {
                atom.shorten(symbol.size());
            }
            if symbol.is_global() {
                if self.is_known_everywhere.insert(name) {
                    self.told_twice.remove(name);
                    self.atoms.named.insert(name, number);
                }
            } else if !self.is_known_everywhere.contains(name)
                && self.atoms.named.insert(name, number).is_some()
            {
                self.told_twice.insert(name);
            }
        }
        Ok(())
    }

    fn add_references(
        &mut self,
        file: &File<'a>,
        section: &Section<'a, '_>,
        places: &Places,
    ) -> Result<(), Impossible> {
        for (at, relocation) in section.relocations() {
            let Some(sort) = sort_of(&relocation) else {
                continue;
            };
            let Some((number, inside)) = find(places, section.index(), at) else {
                continue;
            };
            let mut away = relocation.addend();
            if sort == Sort::Apart {
                away -= inside as i64;
            }
            if sort == Sort::Pointer && relocation.has_implicit_addend() {
                away = self.atoms.all[number].take_pointer(inside as usize);
            }
            let (to, away) = target_of(file, &relocation, away, places)?;
            self.atoms.all[number].references.push(Reference {
                at: inside,
                sort,
                to,
                away,
            });
        }
        Ok(())
    }
}

fn target_of<'a>(
    file: &File<'a>,
    relocation: &Relocation,
    away: i64,
    places: &Places,
) -> Result<(Target<'a>, i64), Impossible> {
    let index = match relocation.target() {
        RelocationTarget::Symbol(index) => index,
        RelocationTarget::Section(index) => {
            let start = file.section_by_index(index)?.address();
            return Ok(part_of(places, index, away - start as i64).unwrap_or(NOWHERE));
        }
        _ => return Ok(NOWHERE),
    };
    let symbol = file.symbol_by_index(index)?;
    if let Some(section) = symbol.section_index() {
        if symbol.kind() == SymbolKind::Section {
            return Ok(part_of(places, section, away).unwrap_or(NOWHERE));
        }
        let at = symbol.address() - file.section_by_index(section)?.address();
        if let Some((number, inside)) = find(places, section, at) {
            return Ok((Target::Atom(number), away + inside as i64));
        }
    }
    let name = symbol.name()?;
    let is_weak = symbol.is_weak();
    Ok((Target::Name { name, is_weak }, away))
}

const NOWHERE: (Target<'static>, i64) = (
    Target::Name {
        name: "",
        is_weak: false,
    },
    0,
);

fn part_of(places: &Places, section: SectionIndex, at: i64) -> Option<(Target<'static>, i64)> {
    let (number, inside) = find(places, section, at.max(0) as u64)?;
    Some((Target::Atom(number), inside as i64 + at.min(0)))
}

fn find(places: &Places, section: SectionIndex, at: u64) -> Option<(usize, u64)> {
    let (starts, first) = places.get(&section)?;
    let part = starts.partition_point(|start| *start <= at) - 1;
    Some((first + part, at - starts[part]))
}

impl Atom<'_> {
    fn shorten(&mut self, size: u64) {
        let content = self.content.to_mut();
        content.truncate(size as usize);
        self.size = size;
    }

    // An object file of Apple has what is to be added in the place of the pointer.
    fn take_pointer(&mut self, at: usize) -> i64 {
        let Some(place) = self.content.to_mut().get_mut(at..at + POINTER) else {
            return 0;
        };
        let away = i64::from_le_bytes(place.try_into().expect("eight bytes"));
        place.fill(0);
        away
    }
}

fn is_a_place(symbol: &object::Symbol<'_, '_>) -> bool {
    let is_named = !matches!(symbol.kind(), SymbolKind::Section | SymbolKind::File);
    let is_mark = |name: &str| name.is_empty() || name.starts_with('$');
    is_named && symbol.name().is_ok_and(|name| !is_mark(name))
}

fn kind_of(section: &Section<'_, '_>) -> Result<Option<(Kind, bool)>, Impossible> {
    const FOR_UNWINDING: [&str; 4] = [
        "__eh_frame",
        "__gcc_except_tab",
        ".eh_frame",
        ".gcc_except_table",
    ];
    const FOR_SYSTEM: [&str; 9] = [
        "__mod_init_func",
        "__mod_term_func",
        "__init_offsets",
        "__objc_",
        "__swift5_",
        ".init_array",
        ".fini_array",
        ".preinit_array",
        ".ctors",
    ];
    let name = section.name()?;
    let is_loaded = match section.flags() {
        SectionFlags::Elf { sh_flags, .. } => sh_flags.contains(object::elf::SHF_ALLOC),
        _ => !matches!(section.segment_name()?, Some("__LD" | "__LLVM")),
    };
    if !is_loaded || FOR_UNWINDING.iter().any(|start| name.starts_with(start)) {
        return Ok(None);
    }
    let is_for_system = FOR_SYSTEM.iter().any(|start| name.starts_with(start));
    let is_constant = name.starts_with(".data.rel.ro") || name == "__const";
    let kind = match section.kind() {
        SectionKind::Text => Kind::Code,
        SectionKind::ReadOnlyData | SectionKind::ReadOnlyString => Kind::Constant,
        SectionKind::Data | SectionKind::Unknown if is_constant || is_for_system => Kind::Constant,
        SectionKind::Data | SectionKind::UninitializedData => Kind::Variable,
        SectionKind::TlsVariables => Kind::PlaceOfThread,
        SectionKind::Tls | SectionKind::UninitializedTls => Kind::StartOfThread,
        _ => return Ok(None),
    };
    Ok(Some((kind, is_for_system)))
}

// On Linux each constant has a section, and so have the tables of a function, with its name.
fn may_have_tables(section: &str) -> bool {
    const OTHERS: [&str; 3] = [".rodata..L", ".rodata.cst", ".rodata.str"];
    let is_of_function = section.starts_with(".rodata.");
    section == "__const" || is_of_function && !OTHERS.iter().any(|start| section.starts_with(start))
}

fn starts_in(section: &Section<'_, '_>, symbols: &[u64]) -> Result<Vec<u64>, Impossible> {
    let name = section.name()?;
    let size = match section.flags() {
        SectionFlags::MachO { flags, .. } => match flags.typ() {
            S_4BYTE_LITERALS => Some(4),
            S_8BYTE_LITERALS => Some(8),
            S_16BYTE_LITERALS => Some(16),
            _ => None,
        },
        _ => name.strip_prefix(".rodata.cst").and_then(|size| {
            let digits = size.split('.').next().unwrap_or_default();
            digits.parse::<usize>().ok()
        }),
    };
    if let Some(size) = size.filter(|size| *size > 0) {
        return Ok((0..section.size().max(1)).step_by(size).collect());
    }
    let is_of_texts = name.starts_with(".rodata.str1.")
        || name == "__cstring" && section.kind() == SectionKind::ReadOnlyString;
    let mut starts = vec![0];
    if is_of_texts {
        let ends = section.data()?.iter().zip(1..);
        starts.extend(ends.filter(|(byte, _)| **byte == 0).map(|(_, next)| next));
    } else {
        starts.extend(symbols);
    }
    starts.retain(|start| *start < section.size() || *start == 0);
    starts.sort_unstable();
    starts.dedup();
    Ok(starts)
}
