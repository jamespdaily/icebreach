//! Who made what: every card with its artist, and beside them everyone else.

use bevy::prelude::*;
use icebreach_engine::{CardDef, cards};

use crate::choices::{Face, Pen, column};
use crate::decks::{PANEL_LEFT, PANEL_WIDE};
use crate::game::{Go, Pick, Screen, Table};
use crate::grid::{Cell, Item, SHELF, Under, fitted};
use crate::hud::{INK, Letters, PANEL, Redrawn, SOFT, Size, light};
use crate::likes::Stats;
use crate::menu::{page, spot};
use crate::saves::VERSION;
use crate::table::TEAL;
use crate::theme::Theme;

/// What is said about everything that is not on a card.
const ABOUT: [(&str, &str); 5] = [
    (
        "Cards and art",
        "By Null Signal Games and the artists named under each card, used with Null \
         Signal's permission. This is a free fan project, which Null Signal Games has \
         not made or endorsed.",
    ),
    ("Symbols", "By Null Signal Games, under CC BY-ND 4.0."),
    (
        "Decks",
        "The published decks, and the pictures of the cards, are from NetrunnerDB. The \
         opponent learned from decks that people shared there.",
    ),
    (
        "Lettering",
        "Inter by the Inter Project Authors, Saira Condensed by the Saira Project \
         Authors and Barlow by the Barlow Project Authors, under the SIL Open Font \
         License.",
    ),
    (
        "Built with",
        "Bevy, Rust and the work of many others, who are in LICENSES.txt beside the \
         game.",
    ),
];

/// Every card, with those of each artist together.
pub fn cells() -> Vec<Cell> {
    let mut all: Vec<&CardDef> = cards::all().iter().collect();
    all.sort_by_key(|def| (def.artist.to_lowercase(), def.title));
    let cells = all.into_iter().map(|def| {
        let (name, about) = caption(def);
        Cell {
            item: Item::Exhibit(def.id),
            front: Some(def.id),
            chosen: false,
            full: false,
            under: Under::Words {
                name,
                stats: Stats::default(),
                about,
                warning: false,
            },
        }
    });
    cells.collect()
}

/// The artist of a card and its title, or both lines for the artist if one is
/// too short: nobody's name is cut off here.
fn caption(def: &CardDef) -> (String, String) {
    let wide = SHELF.for_name();
    let fits = |words: &str| fitted(words, Size::Label, wide) == words;
    let artist = def.artist;
    if fits(artist) {
        return (artist.to_owned(), fitted(def.title, Size::Small, wide));
    }
    let ends = artist.match_indices(' ').map(|(end, _)| end);
    let end = (artist.find(" (").or_else(|| artist.find(" &")))
        .or_else(|| ends.rev().find(|end| fits(&artist[..*end])))
        .unwrap_or(artist.len());
    let (first, rest) = artist.split_at(end);
    (first.to_owned(), rest.trim_start().to_owned())
}

/// Draws what is around the cards.
pub fn draw(
    mut commands: Commands,
    table: Res<Table>,
    letters: Res<Letters>,
    theme: Res<Theme>,
    mut faces: ResMut<Assets<Face>>,
) {
    if table.on != Screen::Credits || !(table.is_changed() || theme.is_changed()) {
        return;
    }
    let mut pen = Pen {
        letters: &letters,
        theme: *theme,
        faces: &mut faces,
    };
    let l = pen.letters;
    commands.spawn((
        Redrawn,
        Node {
            width: percent(100),
            height: percent(100),
            ..spot(0.0, 0.0)
        },
        BackgroundColor(PANEL.with_alpha(0.8)),
        GlobalZIndex(5),
        Pickable::IGNORE,
    ));
    commands
        .spawn((Redrawn, page(Vec2::new(1920.0, 1080.0), 7)))
        .with_children(|page| {
            pen.way_back(page, Pick::Go(Go::Home));
            pen.name_menu(page, "Credits");
            page.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(PANEL_LEFT),
                    width: px(PANEL_WIDE),
                    height: px(1080),
                    padding: UiRect::axes(px(36), px(40)),
                    ..column(AlignItems::Start, 26.0)
                },
                BackgroundColor(PANEL.with_alpha(1.0)),
                Pickable::IGNORE,
            ))
            .with_children(|panel| {
                panel
                    .spawn((column(AlignItems::Start, 2.0), Pickable::IGNORE))
                    .with_children(|name| {
                        name.spawn(l.text("ICEBREACH", Size::Purse, INK));
                        name.spawn(l.text(&format!("Version {VERSION}"), Size::Words, SOFT));
                    });
                for (what, who) in ABOUT {
                    panel
                        .spawn((column(AlignItems::Start, 6.0), Pickable::IGNORE))
                        .with_children(|lines| {
                            lines.spawn(l.text(what, Size::Strong, light(TEAL)));
                            lines.spawn(l.text(who, Size::Words, SOFT));
                        });
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_card_is_shown_once_under_its_artist() {
        let cells = cells();
        assert_eq!(cells.len(), cards::all().len());
        let artists = cells.iter().map(|cell| match &cell.under {
            Under::Words { name, .. } => name.to_lowercase(),
            Under::Copies { .. } => panic!("it says who made it"),
        });
        let artists: Vec<_> = artists.collect();
        assert!(artists.is_sorted() && artists.iter().all(|name| !name.is_empty()));
    }

    #[test]
    fn no_artist_is_cut_off() {
        for def in cards::all() {
            let (first, second) = caption(def);
            let whole = first == def.artist || format!("{first} {second}") == def.artist;
            assert!(whole, "{first} / {second}");
            for (line, size) in [(&first, Size::Label), (&second, Size::Small)] {
                assert_eq!(&fitted(line, size, SHELF.for_name()), line);
            }
        }
    }
}
