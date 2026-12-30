//! Assemblies for the unit tests: whole by the format of ECMA-335, with a name, and with nothing in them that could run.

/// Where the only section begins in the file.
const SECTION_START: usize = 352;

/// The address of the section in the loaded program.
const SECTION_ADDRESS: u32 = 0x2000;

/// Returns the smallest assembly that is whole and called `name`, with `content` at its end.
pub(crate) fn sample_assembly(name: &str, content: &[u8]) -> Vec<u8> {
    let mut section = vec![0_u8; 72];
    // The header of .NET says where the description is, right behind it.
    write(&mut section, 8, &(SECTION_ADDRESS + 72).to_le_bytes());
    section.extend_from_slice(&description(name));
    section.extend_from_slice(content);

    let length = u32::try_from(section.len()).unwrap_or(u32::MAX);
    let mut bytes = vec![0_u8; SECTION_START];
    write(&mut bytes, 0, b"MZ");
    write(&mut bytes, 60, &64_u32.to_le_bytes());
    write(&mut bytes, 64, b"PE\0\0");
    write(&mut bytes, 70, &1_u16.to_le_bytes());
    write(&mut bytes, 84, &224_u16.to_le_bytes());
    write(&mut bytes, 88, &0x10B_u16.to_le_bytes());
    write(&mut bytes, 296, &SECTION_ADDRESS.to_le_bytes());
    write(&mut bytes, 312 + 12, &SECTION_ADDRESS.to_le_bytes());
    write(&mut bytes, 312 + 16, &length.to_le_bytes());
    write(&mut bytes, 312 + 20, &u32::try_from(SECTION_START).unwrap_or(u32::MAX).to_le_bytes());
    bytes.extend_from_slice(&section);
    bytes
}

/// Puts `part` over the bytes of `bytes` at `start`.
fn write(bytes: &mut [u8], start: usize, part: &[u8]) {
    bytes[start..start + part.len()].copy_from_slice(part);
}

/// Returns the description of an assembly called `name`: a table with its module, one with a type that it uses and the one with its name, and the texts.
fn description(name: &str) -> Vec<u8> {
    let mut tables = vec![0_u8, 0, 0, 0, 2, 0, 0, 1];
    tables.extend_from_slice(&(1_u64 | 1 << 1 | 1 << 32).to_le_bytes());
    tables.extend_from_slice(&[0; 8]);
    tables.extend_from_slice(&[1, 0, 0, 0].repeat(3));
    // The module has ten bytes, the type six, and before the name of the assembly are eighteen.
    tables.extend_from_slice(&[0; 10 + 6 + 18]);
    tables.extend_from_slice(&[1, 0, 0, 0]);
    tables.resize(tables.len().next_multiple_of(4), 0);

    let mut bytes = b"BSJB\x01\0\x01\0\0\0\0\0\x04\0\0\0v4\0\0\0\0\x02\0".to_vec();
    let first = 56_u32;
    let length = u32::try_from(tables.len()).unwrap_or(u32::MAX);
    bytes.extend_from_slice(&first.to_le_bytes());
    bytes.extend_from_slice(&length.to_le_bytes());
    bytes.extend_from_slice(b"#~\0\0");
    bytes.extend_from_slice(&(first + length).to_le_bytes());
    bytes.extend_from_slice(&u32::try_from(name.len() + 2).unwrap_or(u32::MAX).to_le_bytes());
    bytes.extend_from_slice(b"#Strings\0\0\0\0");
    bytes.extend_from_slice(&tables);
    bytes.push(0);
    bytes.extend_from_slice(name.as_bytes());
    bytes.push(0);
    bytes
}
