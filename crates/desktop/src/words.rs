//! What cards say, for reading a card without its small print.

use std::collections::HashMap;
use std::sync::LazyLock;

use icebreach_play::show::Name;

/// Card texts from NetrunnerDB, with its marks for symbols and for words that
/// stand out.
static TEXTS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let sets = [
        include_str!("../../../tools/text/system_gateway.json"),
        include_str!("../../../tools/text/elevation.json"),
        include_str!("../../../tools/text/vantage_point.json"),
        include_str!("../../../tools/text/rebellion_without_rehearsal.json"),
        include_str!("../../../tools/text/the_automata_initiative.json"),
        include_str!("../../../tools/text/parhelion.json"),
        include_str!("../../../tools/text/midnight_sun.json"),
        include_str!("../../../tools/text/uprising.json"),
        include_str!("../../../tools/text/downfall.json"),
    ];
    let set = |json| -> HashMap<String, String> {
        serde_json::from_str(json).expect("the card texts are sound")
    };
    sets.into_iter().flat_map(set).collect()
});

/// Part of a word: letters, or a symbol of the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Letters { text: String, look: Look },
    Symbol(String),
}

/// How words are printed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    #[default]
    Plain,
    /// Words the rules give a meaning.
    Strong,
    /// Reminders, which are not rules themselves.
    Aside,
}

/// What stays together on one line.
pub type Word = Vec<Piece>;

/// The text of a card: its lines, and the words of each.
pub fn text_of(card: Name) -> Vec<Vec<Word>> {
    TEXTS.get(card).map(|text| lines(text)).unwrap_or_default()
}

/// Everything a card says, as plain words to look for something in.
pub fn plain_text_of(card: Name) -> String {
    let mut plain = String::new();
    for word in text_of(card).into_iter().flatten() {
        for piece in word {
            match piece {
                Piece::Letters { text, .. } => plain.push_str(&text),
                Piece::Symbol(symbol) => {
                    plain.push(' ');
                    plain.push_str(&symbol);
                }
            }
        }
        plain.push(' ');
    }
    plain
}

fn lines(text: &str) -> Vec<Vec<Word>> {
    // Printed as a word, though the database has a mark for it.
    let text = text.replace("[interrupt]", "<strong>Interrupt</strong>");
    let text = text.replace("<li>", "\n• ");
    let mut look = Look::Plain;
    let lines = text.lines().map(|line| words(line, &mut look));
    lines.filter(|line| !line.is_empty()).collect()
}

fn words(mut line: &str, look: &mut Look) -> Vec<Word> {
    let mut words = vec![Word::new()];
    while let Some(first) = line.chars().next() {
        let marked = |close| line[1..].split_once(close);
        if first == '<'
            && let Some((tag, rest)) = marked('>')
        {
            match tag {
                "strong" => *look = Look::Strong,
                "em" => *look = Look::Aside,
                "/strong" | "/em" => *look = Look::Plain,
                _ => {}
            }
            line = rest;
        } else if first == '['
            && let Some((symbol, rest)) = marked(']')
        {
            if symbol.chars().all(|c| c.is_ascii_digit()) {
                // How strong a trace is, printed small beside the word.
                words.push(Word::new());
                let text = symbol.to_owned();
                add(&mut words, Piece::Letters { text, look: *look });
            } else {
                add(&mut words, Piece::Symbol(symbol.to_owned()));
            }
            line = rest;
        } else if first == ' ' {
            words.push(Word::new());
            line = &line[1..];
        } else {
            let marks = [' ', '<', '['];
            let after = first.len_utf8();
            let end = line[after..].find(marks).map_or(line.len(), |i| i + after);
            let text = line[..end].to_owned();
            add(&mut words, Piece::Letters { text, look: *look });
            line = &line[end..];
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

fn add(words: &mut [Word], piece: Piece) {
    if let Some(word) = words.last_mut() {
        word.push(piece);
    }
}

#[cfg(test)]
mod tests {
    use icebreach_play::Matchup;

    use super::*;

    fn letters(text: &str, look: Look) -> Piece {
        let text = text.to_owned();
        Piece::Letters { text, look }
    }

    #[test]
    fn symbols_stay_with_the_number_before_them() {
        let read = lines("Pay 2[credit]: <strong>Break</strong> it.\n[click] <em>(Once.)</em>");
        let credit = Piece::Symbol("credit".to_owned());
        let plain = |text| letters(text, Look::Plain);
        assert_eq!(
            read,
            [
                vec![
                    vec![plain("Pay")],
                    vec![plain("2"), credit, plain(":")],
                    vec![letters("Break", Look::Strong)],
                    vec![plain("it.")],
                ],
                vec![
                    vec![Piece::Symbol("click".to_owned())],
                    vec![letters("(Once.)", Look::Aside)],
                ],
            ]
        );
    }

    #[test]
    fn the_strength_of_a_trace_is_a_number() {
        let read = lines("Trace[4]. If");
        let words = ["Trace", "4", ".", "If"].map(|text| letters(text, Look::Plain));
        let [trace, four, stop, then] = words;
        assert_eq!(read, [vec![vec![trace], vec![four, stop], vec![then]]]);
    }

    #[test]
    fn every_card_in_a_deck_can_be_read() {
        const SYMBOLS: [&str; 7] = [
            "click",
            "credit",
            "link",
            "mu",
            "recurring-credit",
            "subroutine",
            "trash",
        ];
        for def in Matchup::ALL.into_iter().flat_map(Matchup::cards) {
            let read = text_of(def.id);
            assert!(!read.is_empty(), "{} has no text", def.id);
            for piece in read.iter().flatten().flatten() {
                match piece {
                    Piece::Symbol(symbol) => {
                        assert!(SYMBOLS.contains(&symbol.as_str()), "{symbol}");
                    }
                    Piece::Letters { text, .. } => {
                        assert!(!text.contains(['<', '[', '>', ']']), "{text}");
                    }
                }
            }
        }
    }
}
