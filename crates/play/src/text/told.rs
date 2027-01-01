//! Turning words that are written to the Runner round for the Corp.

use std::sync::LazyLock;

use icebreach_engine::Side;

use super::sentence;

/// What was written to the Runner, in words for this reader.
///
/// Everything on the table is written once, with the Runner as "you". For the
/// Corp this turns it round: "The Corp trashes one of your programs" becomes
/// "You trash one of the Runner's programs".
pub fn told_to(reader: Side, text: &str) -> String {
    match reader {
        Side::Runner => text.to_owned(),
        Side::Corp => {
            let mut named = MISTAKEN.iter().filter(|title| text.contains(**title));
            match named
                .next()
                .and_then(|title| text.split_once(title).map(|it| (it, title)))
            {
                Some(((before, after), title)) => {
                    format!(
                        "{}{title}{}",
                        told_to(reader, before),
                        told_to(reader, after)
                    )
                }
                None => turned_round(text),
            }
        }
    }
}

/// Titles that say "you" or "lose", but do not talk to anyone.
static MISTAKEN: LazyLock<Vec<&str>> = LazyLock::new(|| {
    let titles = icebreach_engine::cards::all().iter().map(|def| def.title);
    titles
        .filter(|title| turned_round(title) != *title)
        .collect()
});

/// Who the word before was, which tells what form a verb takes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Subject {
    /// It was "the Corp", and is "you" now.
    Corp,
    /// It was "you", and is "the Runner" now.
    Runner,
    None,
}

impl Subject {
    /// Nobody, if the sentence stops there.
    const fn unless(self, mark: &str) -> Self {
        if mark.is_empty() { self } else { Self::None }
    }
}

fn turned_round(text: &str) -> String {
    let mut words = text.split(' ').peekable();
    let mut all: Vec<String> = Vec::new();
    let mut subject = Subject::None;
    while let Some(word) = words.next() {
        let next = words.peek().copied().unwrap_or_default();
        // A name is not to be mistaken for the player: "the Corp" is only ever
        // followed by what it does.
        let bare = word.trim_end_matches(['.', ',', '?', '!', ':', ';']);
        let mark = &word[bare.len()..];
        let capital = word.starts_with(char::is_uppercase);
        let as_before = |said: &str| {
            let said = if capital {
                sentence(said)
            } else {
                said.to_owned()
            };
            format!("{said}{mark}")
        };
        let (said, then) = match bare {
            "the" | "The" if next.starts_with("Corp") => {
                let corp = words.next().unwrap_or_default();
                let mark = corp.trim_start_matches("Corp");
                let said = match mark.strip_prefix("'s") {
                    Some(mark) => format!("your{mark}"),
                    None => format!("you{mark}"),
                };
                (as_before(&said), Subject::Corp.unless(mark))
            }
            "Corp" if !next.starts_with("card") => (as_before("you"), Subject::Corp.unless(mark)),
            "you" | "You" => (as_before("the Runner"), Subject::Runner.unless(mark)),
            "your" | "Your" => {
                let one_of_a_kind = ["grip", "stack", "heap", "rig"];
                let next = next.trim_end_matches(['.', ',', '?', '!', ':']);
                if one_of_a_kind.contains(&next) {
                    (as_before("the"), Subject::None)
                } else {
                    (as_before("the Runner's"), Subject::None)
                }
            }
            verb if subject == Subject::Corp => (as_before(&with_you(verb)), Subject::None),
            verb if subject == Subject::Runner => (as_before(&with_them(verb)), Subject::None),
            // What a card tells the Runner to do, it lets the Corp do to them.
            "take" | "Take" if text.contains(" tag") => {
                (as_before("give the Runner"), Subject::None)
            }
            "lose" | "Lose" => (as_before("make the Runner lose"), Subject::None),
            _ => (word.to_owned(), Subject::None),
        };
        subject = then;
        all.push(said);
    }
    all.join(" ")
}

/// A verb that followed "the Corp", as it follows "you".
fn with_you(verb: &str) -> String {
    match verb {
        "has" => "have".to_owned(),
        "is" => "are".to_owned(),
        "was" => "were".to_owned(),
        "does" => "do".to_owned(),
        verb if ["shes", "ches", "sses", "xes"]
            .iter()
            .any(|end| verb.ends_with(end)) =>
        {
            verb[..verb.len() - 2].to_owned()
        }
        verb => verb.strip_suffix('s').unwrap_or(verb).to_owned(),
    }
}

/// A verb that followed "you", as it follows "the Runner".
fn with_them(verb: &str) -> String {
    const SAME: [&str; 26] = [
        "may", "can", "can't", "could", "would", "must", "had", "took", "drew", "lost", "found",
        "put", "got", "chose", "beat", "spent", "stole", "made", "broke", "ran", "didn't", "bid",
        "won", "back", "out", "to",
    ];
    match verb {
        "have" => "has".to_owned(),
        "are" => "is".to_owned(),
        "were" => "was".to_owned(),
        "do" => "does".to_owned(),
        verb if verb.is_empty() || SAME.contains(&verb) || verb.ends_with("ed") => verb.to_owned(),
        verb if ["sh", "ch", "ss", "x"]
            .iter()
            .any(|end| verb.ends_with(end)) =>
        {
            format!("{verb}es")
        }
        verb => format!("{verb}s"),
    }
}
