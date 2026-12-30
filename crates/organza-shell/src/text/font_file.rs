//! What a system that draws text has to be told of a font file: its family, its weights and its slant.

/// What a font file that an app ships says of itself.
#[derive(Debug, PartialEq)]
pub struct FontFile {
    /// The names of its family: the typographic one and that of four styles.
    pub names: Vec<String>,
    /// The first and the last weight that it has.
    pub weights: (u16, u16),
    /// Whether its letters lean.
    pub italic: bool,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(*data.get(at..)?.first_chunk()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(*data.get(at..)?.first_chunk()?) as usize)
}

/// The table `tag` of the font `data`.
fn table(data: &[u8], tag: [u8; 4]) -> Option<&[u8]> {
    let records = data.get(12..)?.as_chunks::<16>().0.iter().take(u16_at(data, 4)?.into());
    let record = records.into_iter().find(|record| record[..4] == tag)?;
    let (start, length) = (u32_at(record, 8)?, u32_at(record, 12)?);
    data.get(start..start.checked_add(length)?)
}

impl FontFile {
    /// Reads `data`. `None` when it is not a font of its own.
    pub fn read(data: &[u8]) -> Option<FontFile> {
        let names = names(table(data, *b"name")?);
        if names.is_empty() {
            return None;
        }
        let style = table(data, *b"OS/2");
        let weight = style.and_then(|style| u16_at(style, 4)).unwrap_or(400).clamp(1, 1000);
        let weights = table(data, *b"fvar").and_then(weights).unwrap_or((weight, weight));
        let italic = style.and_then(|style| u16_at(style, 62)).is_some_and(|bits| bits & 1 != 0);
        Some(FontFile { names, weights, italic })
    }

    /// Its weights in the words of CSS.
    pub fn weight(&self) -> String {
        format!("{} {}", self.weights.0, self.weights.1)
    }
}

/// The ends of the axis of weight in the table `fvar`.
fn weights(table: &[u8]) -> Option<(u16, u16)> {
    let (first, count, size) = (u16_at(table, 4)?, u16_at(table, 8)?, u16_at(table, 10)?);
    let mut axes = (0..count).filter_map(|i| table.get(usize::from(first) + usize::from(i) * usize::from(size)..));
    let axis = axes.find(|axis| axis.starts_with(b"wght"))?;
    // The numbers have 16 bits after the point.
    let [least, most] = [u16_at(axis, 4)?, u16_at(axis, 12)?].map(|weight| weight.clamp(1, 1000));
    Some((least.min(most), most))
}

/// The names of the family in the table `name`, each once.
fn names(table: &[u8]) -> Vec<String> {
    const TYPOGRAPHIC: u16 = 16;
    const FAMILY: u16 = 1;
    let (Some(count), Some(texts)) = (u16_at(table, 2), u16_at(table, 4)) else { return Vec::new() };
    let name = |i: usize| {
        let record = table.get(6 + 12 * i..)?;
        let [platform, id, length, offset] = [0, 6, 8, 10].map(|at| u16_at(record, at));
        let start = usize::from(texts) + usize::from(offset?);
        let bytes = table.get(start..start + usize::from(length?))?;
        let units = bytes.as_chunks::<2>().0.iter().map(|&unit| u16::from_be_bytes(unit));
        let is_wide = matches!(platform?, 0 | 3) && matches!(id?, TYPOGRAPHIC | FAMILY);
        is_wide.then(|| char::decode_utf16(units).collect::<Result<String, _>>().ok())?
    };
    let mut names: Vec<String> = Vec::new();
    for name in (0..count.into()).filter_map(name) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font file with these tables.
    fn file(tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut data = [0, 1, 0, 0, 0, tables.len() as u8].to_vec();
        data.resize(12 + 16 * tables.len(), 0);
        for (i, (tag, bytes)) in tables.iter().enumerate() {
            let (start, record) = (data.len() as u32, 12 + 16 * i);
            data[record..record + 4].copy_from_slice(tag);
            data[record + 8..record + 12].copy_from_slice(&start.to_be_bytes());
            data[record + 12..record + 16].copy_from_slice(&(bytes.len() as u32).to_be_bytes());
            data.extend(bytes);
        }
        data
    }

    /// A table `name` with these names, each with its id.
    fn names_table(names: &[(u16, &str)]) -> Vec<u8> {
        let numbers = |numbers: &[u16]| numbers.iter().flat_map(|n| n.to_be_bytes()).collect::<Vec<u8>>();
        let mut table = numbers(&[0, names.len() as u16, 6 + 12 * names.len() as u16]);
        let mut texts = Vec::new();
        for (id, name) in names {
            let text = numbers(&name.encode_utf16().collect::<Vec<_>>());
            table.extend(numbers(&[3, 1, 0x409, *id, text.len() as u16, texts.len() as u16]));
            texts.extend(text);
        }
        table.extend(texts);
        table
    }

    #[test]
    fn a_file_says_its_family_its_weights_and_its_slant() {
        let name = (*b"name", names_table(&[(1, "Some Light"), (2, "Regular"), (16, "Some"), (1, "Some")]));
        let mut style = vec![0; 64];
        style[4..6].copy_from_slice(&300u16.to_be_bytes());
        style[63] = 1;
        let style = (*b"OS/2", style);
        let read = FontFile::read(&file(&[name.clone(), style.clone()])).unwrap();
        assert_eq!(
            read,
            FontFile { names: vec!["Some Light".into(), "Some".into()], weights: (300, 300), italic: true }
        );
        assert_eq!(read.weight(), "300 300");

        let mut axes = vec![0; 16 + 40];
        for (at, number) in [(4, 16), (8, 2), (10, 20)] {
            axes[at..at + 2].copy_from_slice(&u16::to_be_bytes(number));
        }
        axes[16..20].copy_from_slice(b"opsz");
        axes[36..40].copy_from_slice(b"wght");
        axes[40..42].copy_from_slice(&100u16.to_be_bytes());
        axes[48..50].copy_from_slice(&900u16.to_be_bytes());
        let read = FontFile::read(&file(&[name, style, (*b"fvar", axes)])).unwrap();
        assert_eq!(read.weights, (100, 900));
    }

    #[test]
    fn bytes_that_are_no_font_are_none() {
        assert_eq!(FontFile::read(b""), None);
        assert_eq!(FontFile::read(&file(&[])), None);
        assert_eq!(FontFile::read(&file(&[(*b"name", vec![0; 3])])), None);
        let mut cut = file(&[(*b"name", names_table(&[(1, "Some")]))]);
        cut.truncate(cut.len() - 2);
        assert_eq!(FontFile::read(&cut), None);
    }
}
