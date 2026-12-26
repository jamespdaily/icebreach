//! How much the decks on NetrunnerDB are liked. Only the site's older API says
//! so, for one day at a time and with no way to ask for the most liked. That is
//! why the game comes with the counts, and only asks for the latest days.

use std::collections::HashMap;
use std::fmt::Write;
use std::time::SystemTime;

use icebreach_engine::cards;
use icebreach_play::show::Name;
use serde_json::Value;

use crate::netrunnerdb::{Search, number_of};
use crate::older::identity_in;

/// What people made of a deck.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub likes: u32,
    /// How many have marked it to find it again.
    pub favourites: u32,
    pub comments: u32,
    /// Its author says that it was played in a tournament.
    pub tournament: bool,
}

/// What comes first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// The most liked of the last few months, and then the newest.
    #[default]
    Lately,
    MostLiked,
    Newest,
}

/// A deck that somebody did something with.
#[derive(Clone, Debug, PartialEq)]
struct Noticed {
    /// When it was published, the way the site writes it.
    at: String,
    who: Name,
    stats: Stats,
}

/// The decks that somebody liked, kept, talked about or played in a tournament.
#[derive(Clone, Debug, PartialEq)]
pub struct Likes {
    /// The last day that is in here.
    until: String,
    decks: HashMap<u128, Noticed>,
}

impl Likes {
    /// Those that come with the game, with these over them that were kept, if
    /// they know of later days.
    pub fn latest(kept: Option<&str>, today: u64) -> Self {
        /// Made by `tools/fetch_likes.py`.
        const SHIPPED: &str = include_str!("../assets/likes.txt");
        let mut likes = Self::read(SHIPPED).expect("a test reads it");
        // Days from the future are from when the clock was wrong.
        let later = |kept: &Self| kept.until > likes.until && kept.until <= day(today);
        if let Some(kept) = kept.and_then(Self::read).filter(later) {
            // An older version of the game did not know all identities.
            likes.decks.extend(kept.decks);
            likes.until = kept.until;
        }
        likes
    }

    pub fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let until = lines.next()?.to_owned();
        let deck = |line: &str| {
            let mut parts = line.split(' ');
            let number = number_of(parts.next()?)?;
            let at = parts.next()?.to_owned();
            let mut counts = [0; 4];
            for count in &mut counts {
                *count = parts.next()?.parse().ok()?;
            }
            let [likes, favourites, comments, tournament] = counts;
            let stats = Stats {
                likes,
                favourites,
                comments,
                tournament: tournament > 0,
            };
            let who = cards::find(parts.next()?)?.id;
            Some((number, Noticed { at, who, stats }))
        };
        let decks = lines.map(deck).collect::<Option<_>>()?;
        Some(Self { until, decks })
    }

    pub fn written(&self) -> String {
        let mut text = format!("{}\n", self.until);
        for (number, Noticed { at, who, stats }) in &self.decks {
            let Stats {
                likes,
                favourites,
                comments,
                tournament,
            } = stats;
            let tournament = u32::from(*tournament);
            writeln!(
                text,
                "{number:032x} {at} {likes} {favourites} {comments} {tournament} {who}"
            )
            .expect("a string takes anything");
        }
        text
    }

    pub fn of(&self, number: u128) -> Stats {
        self.decks
            .get(&number)
            .map(|deck| deck.stats)
            .unwrap_or_default()
    }

    /// The days up to today that there may be something new about, or none if
    /// today was asked for.
    pub fn days_to_ask(&self, today: u64) -> Vec<String> {
        /// For this many days after a deck was published, its likes still
        /// change.
        const UNSETTLED: usize = 21;
        /// No player waits for a year of them, nor should the site.
        const MOST: u64 = 120;
        let days: Vec<_> = (0..MOST).rev().map(|ago| day(today - ago)).collect();
        let known = days.iter().take_while(|day| **day <= self.until).count();
        if known == days.len() {
            return Vec::new();
        }
        days[known.saturating_sub(UNSETTLED)..].to_vec()
    }

    /// Takes in what the site says about the decks of one day.
    pub fn take_in(&mut self, day: &str, text: &str) -> Option<()> {
        let page: Value = serde_json::from_str(text).ok()?;
        for deck in page["data"].as_array()? {
            let Some((number, noticed)) = noticed(deck) else {
                continue;
            };
            if noticed.stats == Stats::default() {
                self.decks.remove(&number);
            } else {
                self.decks.insert(number, noticed);
            }
        }
        if *day > *self.until {
            day.clone_into(&mut self.until);
        }
        Some(())
    }
}

/// What the older API says about a deck, if its identity is in the game.
fn noticed(deck: &Value) -> Option<(u128, Noticed)> {
    let noticed = Noticed {
        at: deck["date_creation"].as_str()?.to_owned(),
        who: cards::find(identity_in(deck)?)?.id,
        stats: stats_in(deck),
    };
    // It is written in a line with other things.
    if noticed.at.contains(char::is_whitespace) {
        return None;
    }
    Some((number_of(deck["uuid"].as_str()?)?, noticed))
}

/// How the older API says that a deck is liked.
pub fn stats_in(deck: &Value) -> Stats {
    let count = |name: &str| {
        let count = deck[name].as_u64().unwrap_or_default();
        u32::try_from(count).unwrap_or(u32::MAX)
    };
    Stats {
        likes: count("votes_count"),
        favourites: count("favorites_count"),
        comments: count("comments_count"),
        tournament: deck["tournament_badge"].as_bool().unwrap_or_default(),
    }
}

/// Where a deck is in an order. The greatest comes first.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// How many of its likes count.
    pub score: u32,
    /// When it was published, the way the site writes it.
    pub at: String,
    pub number: u128,
}

/// An order for decks to come in.
pub struct Order {
    sort: Sort,
    /// The first day that is still lately.
    since: String,
}

impl Order {
    pub fn new(sort: Sort, today: u64) -> Self {
        /// In days.
        const LATELY: u64 = 90;
        let since = day(today - LATELY);
        Self { sort, since }
    }

    pub fn place(&self, number: u128, at: &str, stats: Stats) -> Place {
        let counts = match self.sort {
            Sort::Lately => at >= &*self.since,
            Sort::MostLiked => true,
            Sort::Newest => false,
        };
        Place {
            score: if counts { stats.likes } else { 0 },
            at: at.to_owned(),
            number,
        }
    }

    /// The decks that are known to come before all others, or all from
    /// tournaments if only those are looked for. What is typed is not looked at.
    pub fn first(&self, likes: &Likes, search: &Search) -> Vec<Place> {
        let decks = likes.decks.iter().filter_map(|(number, deck)| {
            let place = self.place(*number, &deck.at, deck.stats);
            let first = if search.tournament {
                deck.stats.tournament
            } else {
                place.score > 0
            };
            let wanted = first && search.is_for(cards::find(deck.who)?);
            wanted.then_some(place)
        });
        let mut decks: Vec<_> = decks.collect();
        decks.sort_unstable_by(|one, other| other.cmp(one));
        decks
    }
}

/// How many days there have been since 1970.
pub fn today() -> u64 {
    const DAY: u64 = 24 * 60 * 60;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    // With a clock this wrong nothing is lately, and nothing breaks.
    now.map_or(0, |now| now.as_secs() / DAY).max(365)
}

pub fn this_year() -> usize {
    let day = day(today());
    let year = day.split('-').next().and_then(|year| year.parse().ok());
    year.unwrap_or_default()
}

/// That many days after 1970 began, the way the site writes it.
fn day(since_1970: u64) -> String {
    // Years that begin in March end with the day that is not always there. Such
    // a year was 306 days old on the first of January, 719468 days after the
    // one that everything is counted from.
    let days = since_1970 + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let date = day - (153 * month + 2) / 5 + 1;
    let (month, later) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    format!("{:04}-{month:02}-{date:02}", era * 400 + year + later)
}

#[cfg(test)]
pub mod tests {
    use icebreach_engine::{Faction, Side};
    use serde_json::json;

    use super::*;

    /// What the older API calls it.
    const LOUP_CODE: &str = "30001";
    pub const LOUP: &str = "rene_loup_arcemont_party_animal";

    /// Some decks by their numbers, with their days, likes and whether they are
    /// from a tournament.
    pub fn likes(decks: &[(u32, &str, u32, bool)]) -> Likes {
        let mut text = "2026-12-20\n".to_owned();
        for (number, at, likes, tournament) in decks {
            let tournament = u8::from(*tournament);
            writeln!(
                text,
                "e4894b0d55524444a829{number:012x} {at} {likes} 0 0 {tournament} {LOUP}"
            )
            .expect("a string takes anything");
        }
        Likes::read(&text).expect("it can be read")
    }

    pub fn a_day(likes: u32) -> String {
        let deck = json!({
            "uuid": "e4894b0d-5552-4444-a829-000000000001",
            "date_creation": "2026-12-19T10:00:00+00:00",
            "name": "Mine",
            "user_name": "Someone",
            "cards": { LOUP_CODE: 1, "99999": 2 },
            "votes_count": likes,
            "favorites_count": 0,
            "comments_count": 0,
            "tournament_badge": false,
        });
        json!({ "data": [deck] }).to_string()
    }

    #[test]
    fn the_most_liked_come_first_and_only_those_that_are_looked_for() {
        let today = 20_807;
        let likes = likes(&[
            (1, "2026-12-01T10:00:00+00:00", 3, false),
            (2, "2026-12-02T10:00:00+00:00", 3, true),
            (3, "2025-01-01T10:00:00+00:00", 50, false),
            (4, "2026-12-03T10:00:00+00:00", 0, true),
        ]);
        let first = |change: &dyn Fn(&mut Search)| {
            let mut search = Search {
                side: Side::Runner,
                faction: None,
                identity: None,
                words: String::new(),
                tournament: false,
                sort: Sort::Lately,
            };
            change(&mut search);
            let first = Order::new(search.sort, today).first(&likes, &search);
            // The end of their numbers.
            let first = first.into_iter();
            first.map(|place| place.number & 0xff).collect::<Vec<_>>()
        };
        assert_eq!(first(&|_| {}), [2, 1]);
        assert_eq!(first(&|search| search.sort = Sort::MostLiked), [3, 2, 1]);
        assert!(first(&|search| search.sort = Sort::Newest).is_empty());
        assert_eq!(first(&|search| search.tournament = true), [2, 4]);
        assert!(first(&|search| search.side = Side::Corp).is_empty());
        assert!(first(&|search| search.faction = Some(Faction::Shaper)).is_empty());
        let newest = |search: &mut Search| {
            search.tournament = true;
            search.sort = Sort::Newest;
        };
        assert_eq!(first(&newest), [4, 2]);
    }

    #[test]
    fn days_are_written_as_on_the_site() {
        for (since, written) in [
            (0, "1970-01-01"),
            (11_016, "2000-02-29"),
            (11_017, "2000-03-01"),
            (20_088, "2024-12-31"),
            (20_089, "2025-01-01"),
        ] {
            assert_eq!(day(since), written);
        }
    }

    #[test]
    fn what_comes_with_the_game_can_be_read_and_written() {
        let today = 25_000;
        let shipped = Likes::latest(None, today);
        assert!(shipped.decks.len() > 1000);
        let again = Likes::read(&shipped.written());
        assert_eq!(again.as_ref(), Some(&shipped));
        // Only what was kept later than that counts, if it is whole.
        let one = format!("e4894b0d55524444a829{:012x} 2030-01-01 5 0 0 0 {LOUP}", 1);
        let kept = |until: &str| Likes::latest(Some(&format!("{until}\n{one}")), today);
        let with_it = kept("2038-01-01");
        assert_eq!(with_it.until, "2038-01-01");
        assert_eq!(with_it.decks.len(), shipped.decks.len() + 1);
        for until in ["2020-01-01", "2039-01-01", "2038-01-01\nnothing"] {
            assert_eq!(kept(until), shipped, "{until}");
        }
    }

    #[test]
    fn only_the_latest_days_are_asked_for() {
        let mut known = likes(&[]);
        // The same day as in the text above.
        let day_20 = 20_807;
        assert_eq!(day(day_20), known.until);
        assert!(known.days_to_ask(day_20).is_empty());
        let days = known.days_to_ask(day_20 + 2);
        assert_eq!(days.first().map(|day| &**day), Some("2026-11-30"));
        assert_eq!(days.last().map(|day| &**day), Some("2026-12-22"));
        // After a year away.
        assert_eq!(known.days_to_ask(day_20 + 365).len(), 120);

        assert_eq!(known.take_in("2026-12-19", &a_day(3)), Some(()));
        assert_eq!(known.until, "2026-12-20");
        let number = 0xe489_4b0d_5552_4444_a829_0000_0000_0001;
        assert_eq!(known.of(number).likes, 3);
        // Somebody thought again.
        known.take_in("2026-12-21", &a_day(0));
        assert!(known.decks.is_empty());
        assert_eq!(known.until, "2026-12-21");
        assert_eq!(known.take_in("2026-12-22", "<html>"), None);
        assert_eq!(known.until, "2026-12-21");
    }
}
