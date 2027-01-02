use super::*;
use crysirror_resource::io::memory;

/// A made-up substitution: neither sorted nor its own inverse.
fn table() -> [u8; 256] {
    let mut table: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut state = 77u32;
    for i in (1..256).rev() {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        table.swap(i, (state >> 16) as usize % (i + 1));
    }
    table
}
fn inverse(table: &[u8; 256]) -> [u8; 256] {
    let mut out = [0; 256];
    for (i, &v) in table.iter().enumerate() {
        out[v as usize] = i as u8;
    }
    out
}
fn effective(form: Form) -> [u8; 256] {
    let inverse = inverse(&table());
    std::array::from_fn(|i| form.at(&inverse, i as u8))
}
/// Program bytes: sorted windows that are permutations too, then the table.
fn program() -> Vec<u8> {
    let mut out = b"MZ made-up program".to_vec();
    out.extend((0..=255u8).chain(0..=255));
    out.extend([0; 40]);
    out.extend(table());
    out.extend([0; 40]);
    out
}
/// A zlib stream with one stored block.
fn zlib(plain: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01, 0x01];
    out.extend((plain.len() as u16).to_le_bytes());
    out.extend((!(plain.len() as u16)).to_le_bytes());
    out.extend(plain);
    let (a, b) = plain.iter().fold((1u32, 0u32), |(a, b), v| {
        let a = (a + u32::from(*v)) % 65521;
        (a, (b + a) % 65521)
    });
    out.extend((b << 16 | a).to_be_bytes());
    out
}
fn archive(form: Form, word: u8, files: &[(&str, &[u8])]) -> Arc<dyn AssetReader> {
    let (first, second) = (0x1234_5679u32, 0x0abc_def1u32);
    let product = first.wrapping_mul(second);
    let forward = inverse(&effective(form));
    let (mut index, mut data) = (Vec::new(), Vec::new());
    for (row, (name, plain)) in files.iter().enumerate() {
        index.extend((name.len() as u32).to_le_bytes());
        for (i, b) in name.bytes().enumerate() {
            let key = product.to_le_bytes().iter().fold(row as u8, |sum, b| sum.wrapping_add(*b));
            index.push(b.wrapping_sub((i as u8).wrapping_mul(0xfc)).wrapping_add(key));
        }
        let mut packed = zlib(plain);
        let sum = name.bytes().fold(0u8, |sum, b| sum.wrapping_add(b));
        let shift = word
            .wrapping_sub(sum)
            .wrapping_mul(name.len() as u8)
            .wrapping_add(product as u8)
            .wrapping_mul(plain.len() as u8);
        for (i, b) in packed.iter_mut().take(0x1000 + name.len()).enumerate() {
            *b = forward[b.wrapping_add(shift).wrapping_add(i as u8) as usize];
        }
        index.push(2);
        index.extend(0u32.to_le_bytes());
        for field in [data.len(), packed.len(), plain.len()] {
            index.extend((field as u32).to_le_bytes());
        }
        data.extend(packed);
    }
    let mut out = b"NPA\x01\0\0\0".to_vec();
    out.extend(first.to_le_bytes());
    out.extend(second.to_le_bytes());
    out.extend([1, 1]);
    for field in [files.len(), 0, files.len()] {
        out.extend((field as u32).to_le_bytes());
    }
    out.extend([0; 8]);
    out.extend((index.len() as u32).to_le_bytes());
    out.extend(index);
    out.extend(data);
    memory(out)
}
fn read(source: &Arc<dyn AssetReader>, tables: &Tables) -> Result<Vec<Vec<u8>>> {
    let format = crysirror_formats_arc::legacy_archive("nitroplus/npa").unwrap();
    let mut context = DecodeContext::new(ClientId(1));
    context.keys = crate::archive::keys(ClientId(1), tables)?;
    context.parameters.insert(
        "nitroplus/npa".into(),
        crate::archive::profile()["parameters"]["nitroplus/npa"].clone(),
    );
    let archive = format.open(source.clone(), &context)?;
    let open = |e: &crysirror_resource::ArchiveEntry| {
        crysirror_resource::read_all(archive.open(e.id, &context)?.as_ref(), 1 << 20)
    };
    archive.entries().iter().map(open).collect()
}

#[test]
fn finds_the_table_of_both_program_forms_and_reads_the_archive_with_it() -> Result<()> {
    for form in [Form::Inverse, Form::ComplementCube] {
        // Longer than the masked part of an entry.
        let long: Vec<u8> = (0..5001u32).map(|i| (i * 7) as u8).collect();
        let source = archive(form, 0x5b, &[("boot.ns", b"chapter main{}."), ("long.nss", &long)]);
        let samples = Samples::read(std::slice::from_ref(&source))?.unwrap();
        let tables = samples.find(&program())?.unwrap();
        assert_eq!(tables.archive, effective(form));
        assert_eq!(tables.packet, Some(inverse(&table())));
        assert_eq!(tables.word, 0x5b);
        assert_eq!(read(&source, &tables)?, [b"chapter main{}.".to_vec(), long]);
    }
    Ok(())
}
#[test]
fn a_second_archive_decides_between_words_that_fit_the_first() -> Result<()> {
    for form in [Form::Inverse, Form::ComplementCube] {
        // 10 * 4 letters: eight words fit it. 7 * 3 letters: only one does.
        let even = archive(form, 0xc7, &[("system.ini", b"[a]\n")]);
        let odd = archive(form, 0xc7, &[("ab.nss7", b"{;}")]);
        let first = Samples::read(std::slice::from_ref(&even))?.unwrap();
        let tables = first.find(&program())?.unwrap();
        assert_eq!(tables.word, 0xc7 % 32);
        assert_eq!(read(&even, &tables)?, [b"[a]\n"]);
        assert!(read(&odd, &tables).map_or(true, |files| files != [b"{;}"]));

        let archives = [even, odd];
        let tables = Samples::read(&archives)?.unwrap().find(&program())?.unwrap();
        assert_eq!(tables.word, 0xc7);
        for (source, text) in archives.iter().zip([&b"[a]\n"[..], b"{;}"]) {
            assert_eq!(read(source, &tables)?, [text]);
        }
    }
    Ok(())
}
#[test]
fn a_program_without_the_table_and_plain_archives_give_no_tables() -> Result<()> {
    let source = archive(Form::Inverse, 9, &[("boot.nss", b"chapter main{}.")]);
    let samples = Samples::read(std::slice::from_ref(&source))?.unwrap();
    let sorted: Vec<u8> = (0..=255u8).chain(0..=255).collect();
    assert!(samples.find(&sorted)?.is_none());
    assert!(samples.find(b"MZ")?.is_none());

    let mut plain = crysirror_resource::read_all(source.as_ref(), 1 << 20)?;
    plain[16] = 0;
    assert!(Samples::read(&[memory(plain.clone())])?.is_none());
    plain.truncate(60);
    plain[16] = 1;
    assert!(Samples::read(&[memory(plain)]).is_err());
    Ok(())
}
#[test]
fn permutation_windows_are_found_wherever_no_value_repeats() {
    let mut bytes = vec![3, 3, 3];
    bytes.extend(table());
    bytes.push(table()[0]);
    bytes.push(table()[0]);
    let found: Vec<_> = permutations(&bytes).copied().collect();
    let mut turned = table();
    turned.rotate_left(1);
    assert_eq!(found, [table(), turned]);
}
