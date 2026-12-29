//! The numbers by which the protocol names the parts of a text.

use organza_shell::parts::Unit;

/// The unit that the protocol calls a granularity.
pub fn of_granularity(number: u32) -> Option<Unit> {
    [Unit::Letter, Unit::Word, Unit::Sentence, Unit::Line, Unit::Line].get(number as usize).copied()
}

/// The unit that the older calls name by where it starts or ends.
pub fn of_boundary(number: u32) -> Option<Unit> {
    let named = [Unit::Word, Unit::Word, Unit::Sentence, Unit::Sentence, Unit::Line, Unit::Line];
    if number == 0 { Some(Unit::Letter) } else { named.get(number as usize - 1).copied() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_of_the_protocol_stand_for_units() {
        let old: Vec<_> = (0..8).map(of_boundary).collect();
        let [letter, word, sentence, line] = [Unit::Letter, Unit::Word, Unit::Sentence, Unit::Line].map(Some);
        assert_eq!(old, [letter, word, word, sentence, sentence, line, line, None]);
        assert_eq!((0..6).map(of_granularity).collect::<Vec<_>>(), [letter, word, sentence, line, line, None]);
    }
}
