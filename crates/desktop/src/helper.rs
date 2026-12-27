//! What helps somebody who builds a deck, as the editor shows it: cards that go
//! with one of theirs or that they lack, and how the deck stands next to others.

use bevy::prelude::*;
use icebreach_engine::{CardDef, IceKind, cards};
use icebreach_play::Decklist;
use icebreach_play::helper::{self, Compared, Measure, Need, Suggestion, Whose};
use icebreach_play::show::{self, Name, title};

use crate::choices::Pen;
use crate::decks::{Act, INSIDE, link, short};
use crate::game::Pick;
use crate::grid::{POOL, Shape};
use crate::hud::{INK, Letters, PANEL, SOFT, Size, WARNING, light, side_by_side};
use crate::menu::spot;
use crate::result::name_of;
use crate::table::TEAL;

/// How suggested cards are laid out, with room for why they are.
pub const SUGGESTED: Shape = Shape {
    under: 122.0,
    ..POOL
};

/// What cards are suggested for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    /// To play with this card: what people often do, or what they rarely try.
    With { card: Name, rarely: bool },
    /// To have more of something.
    More(Need),
}

/// Cards that are suggested. They stay where they are while the deck changes.
pub struct Suggested {
    pub topic: Topic,
    pub cards: Vec<Suggestion>,
    whose: Whose,
    /// How many published decks play the card, if they are for one.
    decks: usize,
}

impl Suggested {
    /// Looks for them, if there is such a card.
    pub fn look(topic: Topic, list: &Decklist) -> Option<Self> {
        Some(match topic {
            Topic::With { card, rarely } => {
                let identity = cards::find(&list.deck.identity)?;
                let found = helper::partners(identity, cards::find(card)?, rarely);
                Self {
                    topic,
                    cards: found.cards,
                    whose: found.whose,
                    decks: found.decks,
                }
            }
            Topic::More(need) => {
                let (cards, whose) = helper::answers(list, need);
                Self {
                    topic,
                    cards,
                    whose,
                    decks: 0,
                }
            }
        })
    }

    /// Why there are none.
    pub const fn why_none(&self) -> &'static str {
        match self.topic {
            _ if !self.cards.is_empty() => "None of these are what you are looking for.",
            Topic::With { rarely: true, .. } => {
                "Nothing that its rules speak for is rarely played with it."
            }
            _ => "Too few published decks play it to tell.",
        }
    }

    /// What is written under one of them: why it is there, and how many decks
    /// have it.
    pub fn said_of(&self, found: &Suggestion) -> (Option<String>, String) {
        let what = match self.topic {
            Topic::With { .. } => "both",
            Topic::More(_) => "it",
        };
        let percent = (found.share * 100.0).round();
        let how_many = match (found.share > 0.0, percent >= 1.0) {
            (false, _) => "None".to_owned(),
            (_, false) => "Under 1%".to_owned(),
            _ => format!("{percent}%"),
        };
        (found.why.clone(), format!("{how_many} play {what}"))
    }
}

/// Whose decks they are, to go before "decks".
fn whose(whose: Whose, identity: &CardDef) -> &'static str {
    match whose {
        Whose::Identity => called(identity),
        Whose::Faction => short(identity.faction),
        Whose::Side => name_of(identity.side),
    }
}

/// What people call somebody: their nickname, if they have one.
pub fn called(identity: &CardDef) -> &'static str {
    let name = show::short(identity.title);
    let nickname = name.split_once('\u{201c}');
    let nickname = nickname.and_then(|(_, rest)| rest.split_once('\u{201d}'));
    nickname.map_or(name, |(nickname, _)| nickname)
}

/// Whether an icebreaker breaks this kind of ice. Other cards do too, but only
/// now and then.
pub fn is_breaker(def: &CardDef, kind: IceKind) -> bool {
    def.is_icebreaker() && Need::Breaks(kind).is_met_by(def)
}

/// Whether a deck has one.
pub fn has_breaker(list: &Decklist, kind: IceKind) -> bool {
    let mut cards = list.deck.cards.iter().filter_map(|(id, _)| cards::find(id));
    cards.any(|def| is_breaker(def, kind))
}

/// What these cards are, and how they were found.
fn heading(suggested: &Suggested, list: &Decklist) -> Option<(String, String)> {
    let identity = cards::find(&list.deck.identity)?;
    Some(match suggested.topic {
        Topic::With { card, .. } => {
            let name = show::short(title(card));
            let whose = whose(suggested.whose, identity);
            let about = match suggested.decks {
                0 => "No published deck plays it yet".to_owned(),
                1 => format!("From the only published {whose} deck that plays it"),
                decks => format!("From {decks} published {whose} decks that play it"),
            };
            (format!("Goes well with {name}"), about)
        }
        Topic::More(need) => {
            let words = match need {
                Need::Money => "Brings in credits",
                Need::Draw => "Draws cards",
                Need::Icebreakers => "Icebreakers",
                Need::Memory => "Adds memory",
                Need::Ice => "ICE",
                Need::EndsRuns => "ICE that ends the run",
                Need::Breaks(IceKind::Barrier) => "Breaks barriers",
                Need::Breaks(IceKind::CodeGate) => "Breaks code gates",
                Need::Breaks(IceKind::Sentry) => "Breaks sentries",
                Need::Breaks(IceKind::Other) => "Breaks other ICE",
                Need::Safety => "Keeps you from being flatlined",
            };
            let have = match need {
                Need::Breaks(kind) => {
                    let said = if has_breaker(list, kind) {
                        "You have an icebreaker that does."
                    } else {
                        "None of your icebreakers do."
                    };
                    said.to_owned()
                }
                _ => match need.count(&list.deck) {
                    0 => "You have none.".to_owned(),
                    there => format!("You have {there}."),
                },
            };
            let whose = whose(suggested.whose, identity);
            let about = format!(
                "{have} First those that suit your deck, then what most {whose} decks play."
            );
            (words.to_owned(), about)
        }
    })
}

/// Says over the cards what they are suggested for.
pub fn over_suggested(
    page: &mut ChildSpawnerCommands,
    suggested: &Suggested,
    list: &Decklist,
    pen: &Pen,
) {
    let l = pen.letters;
    let Some((words, about)) = heading(suggested, list) else {
        return;
    };
    page.spawn((spot(44.0, 86.0), Pickable::IGNORE))
        .with_child((l.text(&words, Size::Figure, INK), TextLayout::no_wrap()));
    page.spawn((spot(44.0, 121.0), Pickable::IGNORE))
        .with_child(l.text(&about, Size::Small, SOFT));
    if let Topic::With { card, rarely } = suggested.topic {
        page.spawn(side_by_side(12.0, spot(820.0, 93.0)))
            .with_children(|tabs| {
                for (name, which) in [("Often together", false), ("Rarely tried", true)] {
                    let topic = Topic::With {
                        card,
                        rarely: which,
                    };
                    let pick = Pick::Deck(Act::Suggest(topic));
                    pen.choice(tabs, name, which == rarely, 180.0, pick);
                }
            });
    }
    page.spawn((spot(1220.0, 102.0), Pickable::IGNORE))
        .with_children(|place| link(place, "All cards", Act::All, (INK, light(TEAL)), l));
}

/// How much room [`beside_others`] takes.
pub const COMPARED: f32 = 184.0;

/// How high a line of it is.
const ROW: f32 = 28.0;

/// Shows how much of everything the deck has, and how much others do. What it is
/// short of can be clicked, once there is enough in it to tell.
pub fn beside_others(
    panel: &mut ChildSpawnerCommands,
    identity: &CardDef,
    compared: &Compared,
    settled: bool,
    top: f32,
    l: &Letters,
) {
    let whose = whose(compared.whose, identity);
    panel.spawn((
        Node {
            width: px(INSIDE),
            height: px(1),
            ..spot(22.0, top)
        },
        BackgroundColor(SOFT.with_alpha(0.35)),
        Pickable::IGNORE,
    ));
    let words = format!("Next to other {whose} decks");
    let about = format!(
        "The light band is where half of the {} published ones are",
        compared.decks
    );
    for (down, words, size, colour) in [
        (10.0, words, Size::Words, INK),
        (36.0, about, Size::Small, SOFT),
    ] {
        panel
            .spawn((spot(22.0, top + down), Pickable::IGNORE))
            .with_child((l.text(&words, size, colour), TextLayout::no_wrap()));
    }
    let amounts = compared.measures.iter();
    let most = amounts.map(|measure| measure.there.max(measure.usual.1));
    let most = most.max().unwrap_or(0) + 1;
    for (number, measure) in compared.measures.iter().enumerate() {
        let top = top + 66.0 + number as f32 * ROW;
        row(panel, measure, settled && measure.is_low(), most, top, l);
    }
}

fn row(
    panel: &mut ChildSpawnerCommands,
    measure: &Measure,
    low: bool,
    most: usize,
    top: f32,
    l: &Letters,
) {
    /// Where the scale begins and how long it is.
    const SCALE: (f32, f32) = (196.0, 290.0);
    let name = match measure.need {
        Need::Money => "Money",
        Need::Draw => "Card draw",
        Need::Icebreakers => "Icebreakers",
        Need::Memory => "Extra memory",
        Need::Ice => "ICE",
        Need::EndsRuns => "Ends the run",
        Need::Breaks(_) => "Breaks",
        Need::Safety => "Protection",
    };
    let colour = if low { WARNING } else { INK };
    panel
        .spawn((spot(22.0, top), Pickable::IGNORE))
        .with_children(|place| {
            if low {
                let act = Act::Suggest(Topic::More(measure.need));
                link(place, name, act, (WARNING, WARNING), l);
            } else {
                place.spawn(l.text(name, Size::Small, INK));
            }
        });
    let along = |amount: usize| amount as f32 / most as f32 * SCALE.1;
    let mut mark = |from: f32, wide: f32, high: f32, colour: Color| {
        panel.spawn((
            Node {
                width: px(wide),
                height: px(high),
                border_radius: BorderRadius::all(px(3)),
                ..spot(SCALE.0 + from, top + 10.0 - high / 2.0)
            },
            BackgroundColor(colour),
            Pickable::IGNORE,
        ));
    };
    let (least, usual) = measure.usual;
    mark(0.0, SCALE.1, 5.0, SOFT.with_alpha(0.16));
    // Even where nearly all have the same, there is something to see.
    let band = (along(usual) - along(least)).max(0.0) + 14.0;
    mark(along(least) - 7.0, band, 14.0, SOFT.with_alpha(0.55));
    mark(along(measure.there) - 6.0, 12.0, 20.0, PANEL);
    mark(along(measure.there) - 4.0, 8.0, 18.0, colour);
    let node = Node {
        width: px(40),
        justify_content: JustifyContent::End,
        ..spot(INSIDE + 22.0 - 40.0, top)
    };
    panel.spawn(side_by_side(0.0, node)).with_child(l.text(
        &measure.there.to_string(),
        Size::Small,
        colour,
    ));
}

#[cfg(test)]
mod tests {
    use icebreach_play::Matchup;

    use super::*;

    #[test]
    fn everybody_is_called_something_short() {
        let of = |id| called(cards::find(id).expect("it is a card"));
        assert_eq!(of("rene_loup_arcemont_party_animal"), "Loup");
        assert_eq!(of("nbn_reality_plus"), "NBN");
        for def in cards::all().iter().filter(|def| !def.back) {
            if matches!(def.card_type, icebreach_engine::CardType::Identity { .. }) {
                let name = called(def);
                assert!((2..=34).contains(&name.chars().count()), "{name}");
            }
        }
    }

    #[test]
    fn shares_are_never_said_to_be_nothing_when_somebody_does() {
        let list = Matchup::ANARCH_AGAINST_WEYLAND.runner();
        let topic = Topic::More(Need::Draw);
        let suggested = Suggested::look(topic, list).expect("there are cards");
        let mut found = suggested.cards[0].clone();
        let mut said = |share| {
            found.share = share;
            suggested.said_of(&found).1
        };
        assert_eq!(said(0.0), "None play it");
        assert_eq!(said(0.001), "Under 1% play it");
        assert_eq!(said(0.452), "45% play it");
    }
}
