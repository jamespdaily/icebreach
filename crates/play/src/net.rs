//! A small neural network that looks at a game and says how likely the Corp is
//! to win it.
//!
//! It knows a card only by what is printed on it and what it does, which
//! training turns into a few numbers for each, so it can make something of a
//! deck it has never met. Those of the cards in each place are added up, first
//! by server and then across the table, and a few layers make one number of it.
//!
//! `tools/train.py` trains it on games from `examples/games.rs`.

use std::collections::HashMap;
use std::mem::discriminant;
use std::sync::{Arc, LazyLock};

use icebreach_engine::{
    Card, CardDef, Counter, Game, InstalledView, ServerId, ServerView, Setup, Side, View, cards,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use thiserror::Error;

use crate::thinker::outlook;

/// Places cards can be that are not in or in front of a server.
const PLACES: usize = 13;
/// The last two of them, which are the same all game.
const DECKS: [usize; 2] = [11, 12];
/// Places in and in front of each server.
const PLACES_BY_SERVER: usize = 5;
/// Numbers about each server besides its cards.
const SERVER_NUMBERS: usize = 6;
/// Servers told apart. Any more count as part of the last.
const SERVERS: usize = 10;

/// The same for what adds up the table.
const SIZES: Sizes = Sizes {
    places: PLACES,
    numbers: TABLE_NUMBERS,
    by_server: PLACES_BY_SERVER,
    server_numbers: SERVER_NUMBERS,
};

/// A card, where it is, and how much of it is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Its number in [`cards::all`].
    pub card: u16,
    /// Where it is: one of the places above, and then those of each server.
    pub place: u8,
    /// How many copies there are, or how many counters are on it.
    pub count: f32,
}

/// A game as the network sees it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Position {
    /// Numbers about the whole table, and then about each server.
    pub numbers: Vec<f32>,
    /// Every card in it, except those in [`decks`].
    pub cards: Vec<Placed>,
}

static NUMBERS: LazyLock<HashMap<&str, u16>> = LazyLock::new(|| {
    let numbered = cards::all().iter().zip(0..);
    numbered.map(|(def, number)| (def.id, number)).collect()
});

pub(crate) fn number(def: &CardDef) -> u16 {
    NUMBERS[def.id]
}

/// Every card there is with its [`words`], for the training scripts.
#[must_use]
pub fn described() -> Vec<(&'static str, Vec<String>)> {
    let all = cards::all().iter();
    all.map(|def| (def.id, words(def))).collect()
}

/// The two lists the players began with.
#[must_use]
pub fn decks(setup: &Setup) -> Vec<Placed> {
    let lists = [&setup.corp, &setup.runner].into_iter().zip(DECKS);
    lists
        .flat_map(|(deck, place)| {
            deck.cards.iter().map(move |(card, copies)| Placed {
                card: NUMBERS[card.as_str()],
                place: place as u8,
                count: *copies as f32,
            })
        })
        .collect()
}

impl Position {
    /// Everything on the table and in both hands. Players that think ahead only
    /// ever show it games they imagined, so it learns nothing it should not.
    #[must_use]
    pub fn new(game: &Game) -> Self {
        let corp = game.view(Side::Corp);
        let runner = game.view(Side::Runner);
        let mut position = Self::default();
        // What the rules of thumb make of it is a start.
        position.count_table(&corp, &runner, outlook(game, &corp));
        let all = |cards: &[Card]| cards.iter().map(|card| card.def).collect::<Vec<_>>();
        for (place, cards) in [
            vec![corp.own.identity.def],
            vec![corp.opponent.identity.def],
            all(&corp.own.hand),
            all(&corp.own.discard),
            all(&corp.own.score_area),
            all(&corp.opponent.score_area),
        ]
        .into_iter()
        .enumerate()
        {
            position.put(place, cards);
        }
        for card in &runner.rig {
            let Some(known) = card.card.known else {
                continue;
            };
            let counters = card.counters[Counter::Virus] + card.counters[Counter::Power];
            position.place(6, known.def, 1.0);
            position.place(7, known.def, counters.min(12) as f32 / 3.0);
        }
        position.put(8, all(&runner.own.hand));
        position.put(9, all(&runner.own.discard));
        let hosted = corp.hosted.iter().filter_map(|hosted| hosted.card.known);
        position.put(10, hosted.map(|card| card.def));
        for (at, server) in corp.servers.iter().enumerate() {
            position.count_server(at.min(SERVERS - 1), server);
        }
        position
    }

    fn count_table(&mut self, corp: &View, runner: &View, looks: f32) {
        let mut credits = |credits: u32| {
            let credits = credits as f32;
            let numbers = [credits.min(6.0) / 6.0, credits.min(20.0) / 20.0];
            self.numbers.extend(numbers);
            self.numbers.push(credits.ln_1p() / 4.0);
        };
        credits(corp.own.credits);
        credits(corp.opponent.credits);
        credits(corp.funds);
        let on_rig: u32 = corp.rig.iter().map(|c| c.counters[Counter::Credit]).sum();
        let needed = |points: u32, to_win: u32| to_win.saturating_sub(points) as f32 / 7.0;
        let corp_needs = needed(corp.own.points, corp.own.points_to_win);
        let runner_needs = needed(corp.opponent.points, corp.opponent.points_to_win);
        self.numbers.extend([
            looks / 100.0,
            (looks / 30.0).tanh(),
            corp.own.points as f32 / 7.0,
            corp.opponent.points as f32 / 7.0,
            corp_needs,
            runner_needs,
            f32::from(corp_needs <= 3.0 / 7.0),
            f32::from(runner_needs <= 3.0 / 7.0),
            corp.own.hand.len() as f32 / 5.0,
            runner.own.hand.len() as f32 / 5.0,
            f32::from(runner.own.hand.len() < 3),
            corp.own.deck_size as f32 / 45.0,
            runner.own.deck_size as f32 / 45.0,
            f32::from(corp.own.deck_size < 6),
            corp.own.maximum_hand_size as f32 / 5.0,
            runner.own.maximum_hand_size as f32 / 5.0,
            corp.tags.min(6) as f32 / 3.0,
            f32::from(corp.tags > 0),
            corp.core_damage as f32 / 3.0,
            corp.bad_publicity.min(6) as f32 / 3.0,
            corp.memory_used as f32 / 4.0,
            corp.memory_limit as f32 / 4.0,
            corp.turn.min(60) as f32 / 30.0,
            on_rig.min(20) as f32 / 10.0,
        ]);
        debug_assert_eq!(self.numbers.len(), TABLE_NUMBERS);
        let by_server = SERVERS * SERVER_NUMBERS;
        self.numbers.resize(TABLE_NUMBERS + by_server, 0.0);
    }

    fn count_server(&mut self, at: usize, server: &ServerView) {
        let mut hosted = 0;
        for (kind, installed) in [(0, &server.ice), (2, &server.root)] {
            for card in installed {
                hosted += card.counters[Counter::Credit];
                self.place_in_server(at, kind, card);
            }
        }
        let numbers = &mut self.numbers[TABLE_NUMBERS + at * SERVER_NUMBERS..][..SERVER_NUMBERS];
        match server.id {
            ServerId::Hq => numbers[0] = 1.0,
            ServerId::Rd => numbers[1] = 1.0,
            ServerId::Archives => numbers[2] = 1.0,
            ServerId::Remote(_) => numbers[3] = 1.0,
        }
        numbers[4] += server.ice.len() as f32 / 3.0;
        numbers[5] += hosted.min(20) as f32 / 10.0;
    }

    fn place_in_server(&mut self, server: usize, kind: usize, card: &InstalledView) {
        let Some(known) = card.card.known else {
            return;
        };
        let first = PLACES + server * PLACES_BY_SERVER;
        let faceup = usize::from(!card.faceup);
        self.place(first + kind + faceup, known.def, 1.0);
        let advanced = card.counters[Counter::Advancement].min(8) as f32;
        self.place(first + 4, known.def, advanced / 2.0);
    }

    fn put(&mut self, place: usize, cards: impl IntoIterator<Item = &'static CardDef>) {
        for def in cards {
            self.place(place, def, 1.0);
        }
    }

    fn place(&mut self, place: usize, def: &CardDef, count: f32) {
        if count > 0.0 {
            self.cards.push(Placed {
                card: number(def),
                place: place as u8,
                count,
            });
        }
    }
}

/// Numbers about the whole table.
const TABLE_NUMBERS: usize = 33;

/// What the training script has to know about how a [`Position`] is laid out.
#[must_use]
pub fn layout() -> [usize; 5] {
    [
        TABLE_NUMBERS,
        PLACES,
        SERVERS,
        PLACES_BY_SERVER,
        SERVER_NUMBERS,
    ]
}

/// The words of what is printed on a card and what it does. Training goes by
/// them, so that cards alike in those are alike to a network.
#[must_use]
pub fn words(def: &CardDef) -> Vec<String> {
    let mut words = vec![
        format!("side {:?}", def.side),
        format!("faction {:?}", def.faction),
        format!("unique {}", def.unique),
    ];
    // Both the number itself and each one below it, because 5 is more than 4.
    let mut amount = |name: &str, amount: u32| {
        words.push(format!("{name} is {amount}"));
        words.extend((1..=amount.min(20)).map(|least| format!("{name} of {least}")));
    };
    amount("cost", def.cost);
    let printed = format!("{:?}", def.card_type);
    let mut parts = printed.split(|c: char| !c.is_alphanumeric() && c != '_');
    let kind = parts.next().unwrap_or_default().to_owned();
    let mut name = String::new();
    for part in parts.filter(|part| !part.is_empty() && *part != "Some") {
        match part.parse() {
            Ok(number) => amount(&name, number),
            Err(_) => part.clone_into(&mut name),
        }
    }
    words.push(format!("type {kind}"));
    words.extend(def.subtypes.iter().map(|subtype| format!("{subtype:?}")));
    let does = format!("{:?}", def.abilities);
    let does = does.split(|c: char| !c.is_alphanumeric() && c != '_');
    let does: Vec<&str> = does.filter(|word| !word.is_empty()).collect();
    words.extend(does.iter().map(|word| format!("does {word}")));
    // What stands next to each other says who gains and how many.
    words.extend(
        does.windows(2)
            .map(|two| format!("does {} {}", two[0], two[1])),
    );
    words
}

/// Why a trained network could not be read.
#[derive(Debug, Error)]
pub enum NetError {
    /// The file does not begin with what is in it.
    #[error("it does not say what is in it: {0}")]
    Heading(#[from] serde_json::Error),
    /// It is shorter or longer than it says.
    #[error("it has {found} numbers and not {expected}")]
    Size {
        /// How many it has.
        found: usize,
        /// How many it should have.
        expected: usize,
    },
    /// It was made for positions laid out otherwise.
    #[error("it was trained for another kind of position")]
    Layout,
    /// It knows a card that is not in the game.
    #[error("it was trained with {0}, which is not in the game")]
    NoSuchCard(String),
}

/// The first line of the file, which numbers follow.
#[derive(Deserialize)]
struct Heading {
    cards: Vec<String>,
    layout: [usize; 5],
    /// Numbers for each card.
    width: usize,
    /// The sizes of what comes out of each layer.
    server: usize,
    hidden: Vec<usize>,
}

/// What a trained network has learned.
#[derive(Clone, Debug)]
pub struct Net {
    table: Table,
    hidden: Layers,
}

/// Every output is a weighted sum of all the inputs.
#[derive(Clone, Debug)]
pub(crate) struct Layer {
    /// All the weights of the first input, then of the next.
    weights: Vec<f32>,
    biases: Vec<f32>,
}

impl Layer {
    pub(crate) fn read(
        numbers: &mut impl Iterator<Item = f32>,
        inputs: usize,
        outputs: usize,
    ) -> Self {
        Self {
            weights: numbers.take(inputs * outputs).collect(),
            biases: numbers.take(outputs).collect(),
        }
    }

    pub(crate) fn apply(&self, input: &[f32]) -> Vec<f32> {
        let mut output = self.biases.clone();
        self.add_to(&mut output, input);
        output
    }

    /// Adds what these inputs come to, without the biases.
    pub(crate) fn add_to(&self, output: &mut [f32], input: &[f32]) {
        let weights = self.weights.chunks_exact(output.len());
        for (input, weights) in input.iter().zip(weights) {
            // Many places are empty.
            if *input != 0.0 {
                add(output, weights, *input);
            }
        }
    }

    pub(crate) const fn outputs(&self) -> usize {
        self.biases.len()
    }
}

pub(crate) fn add(to: &mut [f32], what: &[f32], times: f32) {
    for (to, what) in to.iter_mut().zip(what) {
        *to += what * times;
    }
}

pub(crate) fn cut_off_below_zero(numbers: &mut [f32]) {
    for number in numbers {
        *number = number.max(0.0);
    }
}

/// Layers that each go by what the one before makes of it, cut off below zero.
#[derive(Clone, Debug)]
pub(crate) struct Layers(Vec<Layer>);

impl Layers {
    /// How many numbers there are in layers of these sizes, from the inputs of
    /// the first to the outputs of the last.
    pub(crate) fn count(sizes: &[usize]) -> usize {
        let layers = sizes.windows(2);
        layers.map(|size| (size[0] + 1) * size[1]).sum()
    }

    pub(crate) fn take(numbers: &mut impl Iterator<Item = f32>, sizes: &[usize]) -> Self {
        let layers = sizes.windows(2);
        Self(
            layers
                .map(|size| Layer::read(numbers, size[0], size[1]))
                .collect(),
        )
    }

    /// Layers of these sizes, if these are exactly all of their numbers.
    pub(crate) fn read(numbers: Vec<f32>, sizes: &[usize]) -> Result<Self, NetError> {
        expect_size(numbers.len(), Self::count(sizes))?;
        Ok(Self::take(&mut numbers.into_iter(), sizes))
    }

    pub(crate) fn apply(&self, input: &[f32]) -> Vec<f32> {
        let [first, rest @ ..] = &self.0[..] else {
            return input.to_vec();
        };
        rest.iter().fold(first.apply(input), |mut inner, layer| {
            cut_off_below_zero(&mut inner);
            layer.apply(&inner)
        })
    }
}

/// How many of everything a network's table has.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sizes {
    /// Places that are not in or in front of a server.
    pub places: usize,
    /// Numbers about the whole table.
    pub numbers: usize,
    /// Places in and in front of each server.
    pub by_server: usize,
    /// Numbers about each server besides its cards.
    pub server_numbers: usize,
}

/// How a network takes in the table: it adds up the cards in each place, and
/// then sees every server the same way.
#[derive(Clone, Debug)]
pub(crate) struct Table {
    /// Numbers for each card, by its number, and then any for one unknown.
    cards: Vec<f32>,
    width: usize,
    server: Layer,
    sizes: Sizes,
}

impl Table {
    pub(crate) const fn new(cards: Vec<f32>, width: usize, server: Layer, sizes: Sizes) -> Self {
        Self {
            cards,
            width,
            server,
            sizes,
        }
    }

    pub(crate) fn card(&self, card: u16) -> &[f32] {
        &self.cards[usize::from(card) * self.width..][..self.width]
    }

    /// Numbers for each card.
    pub(crate) const fn width(&self) -> usize {
        self.width
    }

    /// Numbers for each server.
    pub(crate) const fn server(&self) -> usize {
        self.server.outputs()
    }

    /// What the next layer goes by, and what each server comes to. `numbers` are
    /// about the whole table and then about each server.
    pub(crate) fn add_up<'a>(
        &self,
        cards: impl Iterator<Item = &'a Placed>,
        numbers: &[f32],
    ) -> (Vec<f32>, Vec<f32>) {
        let (width, sizes, size) = (self.width, self.sizes, self.server());
        let (numbers, about_servers) = numbers.split_at(sizes.numbers);
        let count = about_servers.len() / sizes.server_numbers;
        let mut table = vec![0.0; sizes.places * width];
        let into_server = sizes.by_server * width + sizes.server_numbers;
        let mut servers = vec![0.0; count * into_server];
        for placed in cards {
            let place = usize::from(placed.place);
            let to = match place.checked_sub(sizes.places) {
                None => &mut table[place * width..],
                Some(place) => {
                    let (server, place) = (place / sizes.by_server, place % sizes.by_server);
                    &mut servers[server * into_server + place * width..]
                }
            };
            add(&mut to[..width], self.card(placed.card), placed.count);
        }
        let mut all = vec![0.0; size];
        let mut each = vec![0.0; count * size];
        let there = servers
            .chunks_exact_mut(into_server)
            .zip(about_servers.chunks_exact(sizes.server_numbers));
        for ((server, numbers), out) in there.zip(each.chunks_exact_mut(size)) {
            // The first four say which kind it is, and one that is not there is
            // none of them.
            if numbers[..4].iter().all(|number| *number == 0.0) {
                continue;
            }
            server[sizes.by_server * width..].copy_from_slice(numbers);
            let mut server = self.server.apply(server);
            cut_off_below_zero(&mut server);
            add(&mut all, &server, 1.0);
            out.copy_from_slice(&server);
        }
        table.extend(all);
        table.extend(numbers);
        (table, each)
    }
}

/// What was learned about each card, in the order of [`cards::all`]. `ids` says
/// whose the numbers are, `width` for each. A card that is newer than the
/// network is taken for the average of those of its side and type.
pub(crate) fn in_order(ids: &[String], numbers: &[f32], width: usize) -> Vec<f32> {
    let ids = ids.iter().map(String::as_str);
    let known: HashMap<&str, &[f32]> = ids.zip(numbers.chunks_exact(width)).collect();
    let average = |new: &CardDef| {
        let kind = |def: &CardDef| (def.side, discriminant(&def.card_type));
        let alike = cards::all().iter().filter(|def| kind(def) == kind(new));
        let alike: Vec<_> = alike.filter_map(|def| known.get(def.id)).collect();
        let mut average = vec![0.0; width];
        for card in &alike {
            add(&mut average, card, 1.0 / alike.len() as f32);
        }
        average
    };
    cards::all()
        .iter()
        .flat_map(|def| {
            let card = known.get(def.id);
            card.map_or_else(|| average(def), |card| card.to_vec())
        })
        .collect()
}

/// Whether a file has as many numbers as it should.
pub(crate) const fn expect_size(found: usize, expected: usize) -> Result<(), NetError> {
    if found == expected {
        return Ok(());
    }
    Err(NetError::Size { found, expected })
}

/// Reads the first line of a file as JSON. Returns what follows it too.
pub(crate) fn heading_of<T: DeserializeOwned>(file: &[u8]) -> Result<(T, &[u8]), NetError> {
    let end = file.iter().position(|byte| *byte == b'\n');
    let (heading, rest) = file.split_at(end.unwrap_or(file.len()));
    Ok((
        serde_json::from_slice(heading)?,
        rest.get(1..).unwrap_or_default(),
    ))
}

/// Reads the first line of a file as JSON, and what follows it as numbers.
pub(crate) fn numbers_after_heading<T: DeserializeOwned>(
    file: &[u8],
) -> Result<(T, Vec<f32>), NetError> {
    let (heading, rest) = heading_of(file)?;
    let numbers = rest.as_chunks().0.iter();
    let numbers = numbers.map(|bytes| f32::from_le_bytes(*bytes)).collect();
    Ok((heading, numbers))
}

/// The one that comes with the game.
static OURS: LazyLock<Arc<Net>> = LazyLock::new(|| {
    let net = Net::read(include_bytes!("../nets/corp.bin"));
    Arc::new(net.expect("it was trained for this version of the game"))
});

impl Net {
    /// The network the Corp goes by at the table. Whoever adds a card or changes
    /// what a network sees has to train it again.
    #[must_use]
    pub fn ours() -> Arc<Self> {
        Arc::clone(&OURS)
    }

    /// Reads what the training script wrote.
    ///
    /// # Errors
    ///
    /// If it is not a network for this version of the game.
    pub fn read(file: &[u8]) -> Result<Self, NetError> {
        let (heading, numbers): (Heading, _) = numbers_after_heading(file)?;
        if heading.layout != layout() {
            return Err(NetError::Layout);
        }
        let width = heading.width;
        let into_server = PLACES_BY_SERVER * width + SERVER_NUMBERS;
        let into_hidden = PLACES * width + heading.server + TABLE_NUMBERS;
        let mut sizes = vec![into_hidden];
        sizes.extend(&heading.hidden);
        sizes.push(1);
        let expected = heading.cards.len() * width
            + (into_server + 1) * heading.server
            + Layers::count(&sizes);
        expect_size(numbers.len(), expected)?;
        let (known, rest) = numbers.split_at(heading.cards.len() * width);
        let cards = in_order(&heading.cards, known, width);
        let mut rest = rest.iter().copied();
        let server = Layer::read(&mut rest, into_server, heading.server);
        Ok(Self {
            table: Table::new(cards, width, server, SIZES),
            hidden: Layers::take(&mut rest, &sizes),
        })
    }

    /// How likely the Corp is to win, from 0 to 1. `decks` is what [`decks`]
    /// makes of the game's.
    #[must_use]
    pub fn chance(&self, position: &Position, decks: &[Placed]) -> f32 {
        let cards = position.cards.iter().chain(decks);
        let (table, _) = self.table.add_up(cards, &position.numbers);
        let last = self.hidden.apply(&table)[0];
        1.0 / (1.0 + (-last).exp())
    }
}

#[cfg(test)]
mod tests {
    use icebreach_engine::CardType;

    use super::*;
    use crate::scoreboard::play_and_tell;
    use crate::{Matchup, Runner, Scripted};

    /// A network file in which every card is this one number, and so is every
    /// weight of the layers.
    fn file(card: f32, weight: f32) -> Vec<u8> {
        let ids: Vec<&str> = cards::all().iter().map(|def| def.id).collect();
        let heading = serde_json::json!({
            "cards": ids, "layout": layout(), "width": 1, "server": 1, "hidden": [1],
        });
        let weights = (PLACES_BY_SERVER + SERVER_NUMBERS + 1)
            + (PLACES + 1 + TABLE_NUMBERS + 1)
            // The last layer has 1 weight and 1 bias.
            + 2;
        let mut file = heading.to_string().into_bytes();
        file.push(b'\n');
        let numbers = ids.iter().map(|_| card);
        for number in numbers.chain((0..weights).map(|_| weight)) {
            file.extend(number.to_le_bytes());
        }
        file
    }

    #[test]
    fn it_adds_up_the_cards_and_numbers() {
        let net = Net::read(&file(2.0, 0.1)).expect("a network");
        let mut position = Position {
            numbers: vec![0.0; TABLE_NUMBERS + SERVERS * SERVER_NUMBERS],
            cards: Vec::new(),
        };
        let place = |place: usize, count| Placed {
            card: 7,
            place: place as u8,
            count,
        };
        let logit = |position: &Position, decks: &[Placed]| {
            let chance = net.chance(position, decks);
            (chance / (1.0 - chance)).ln()
        };
        let close = |found: f32, expected: f32| {
            assert!((found - expected).abs() < 1e-4, "{found} is not {expected}");
        };
        // Only the two biases, the first through the weight of the last layer.
        close(logit(&position, &[]), 0.1 * 0.1 + 0.1);
        position.numbers[0] = 3.0;
        position.cards.push(place(0, 1.0));
        let table = 0.1 * (3.0 + 2.0 + 2.0 * 3.0) + 0.1;
        close(logit(&position, &[place(DECKS[0], 3.0)]), 0.1 * table + 0.1);
        // The second server, which only counts once it is there.
        position.cards = vec![place(PLACES + PLACES_BY_SERVER, 1.0)];
        close(logit(&position, &[]), 0.1 * (0.3 + 0.1) + 0.1);
        position.numbers[TABLE_NUMBERS + SERVER_NUMBERS] = 1.0;
        let server = 0.1 * (2.0 + 1.0) + 0.1;
        close(
            logit(&position, &[]),
            0.1 * (0.3 + 0.1 * server + 0.1) + 0.1,
        );
    }

    /// It was trained for the cards there are now, and knows who is ahead.
    #[test]
    fn ours_can_tell_who_is_winning() {
        let setup = Matchup::ANARCH_AGAINST_WEYLAND.setup(3);
        let (net, decks) = (Net::ours(), decks(&setup));
        let mut last = 0.0;
        let played = play_and_tell(setup, &mut Scripted, &mut Runner::default(), |game, _| {
            if game.outcome().is_none() {
                last = net.chance(&Position::new(game), &decks);
            }
        });
        let corp_won = played.outcome.winner == Side::Corp;
        assert_eq!(last > 0.5, corp_won, "{last} before the last choice");
    }

    #[test]
    fn a_file_that_does_not_fit_is_refused() {
        let mut short = file(1.0, 1.0);
        short.truncate(short.len() - 4);
        assert!(matches!(Net::read(&short), Err(NetError::Size { .. })));
        assert!(matches!(Net::read(b"nothing"), Err(NetError::Heading(_))));
    }

    /// The networks learned what each number and place means, so none may come to
    /// mean something else without training them again. If that is what was
    /// done, or the scenario changed, this takes the new sum.
    #[test]
    fn what_the_networks_see_means_what_it_did() {
        let sum = |numbers: &[f32], cards: &[Placed]| {
            let mut cards: Vec<String> = cards
                .iter()
                .map(|placed| {
                    // One that is face down has the number after the last.
                    let def = cards::all().get(usize::from(placed.card));
                    let id = def.map_or("unknown", |def| def.id);
                    format!("{id} {} {:.3}", placed.place, placed.count)
                })
                .collect();
            cards.sort();
            let numbers = numbers.iter().map(|number| format!("{number:.3}"));
            let all: Vec<_> = numbers.chain(cards).collect();
            all.join("|")
                .bytes()
                .fold(0xcbf2_9ce4_8422_2325_u64, |sum, byte| {
                    (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
                })
        };
        let game = crate::scenario::start();
        let position = Position::new(&game);
        let question = crate::advice::Question::of(&game).expect("there is a choice");
        let seen = [
            sum(&position.numbers, &position.cards),
            sum(&question.numbers, &question.cards),
        ];
        assert_eq!(seen, [0xfe6a_ac7c_b8eb_2088, 0x0488_a5af_0cd4_4ca1]);
    }

    /// So adding a card does not take training everything again first.
    #[test]
    fn a_card_it_never_saw_is_like_others_of_its_type() {
        let ids: Vec<String> = cards::all().iter().map(|def| def.id.to_owned()).collect();
        let known: Vec<String> = ids
            .iter()
            .filter(|id| *id != "hedge_fund")
            .cloned()
            .collect();
        let numbers = known.iter().map(|id| {
            let def = cards::find(id).expect("it exists");
            f32::from(u8::from(matches!(
                def.card_type,
                CardType::Operation { .. }
            )))
        });
        let cards = in_order(&known, &numbers.collect::<Vec<_>>(), 1);
        let new = ids.iter().position(|id| id == "hedge_fund");
        assert!((cards[new.expect("it exists")] - 1.0).abs() < 1e-3);
        assert_eq!(cards.len(), ids.len());
    }

    /// Every place and number is where the layout says it is, in whole games.
    #[test]
    fn positions_fit_the_layout() {
        for matchup in [Matchup::STARTER, Matchup::ANARCH_AGAINST_WEYLAND] {
            let mut seen = 0;
            let mut runner = Runner::default();
            play_and_tell(matchup.setup(3), &mut Scripted, &mut runner, |game, _| {
                let position = Position::new(game);
                let places = PLACES + SERVERS * PLACES_BY_SERVER;
                assert_eq!(
                    position.numbers.len(),
                    TABLE_NUMBERS + SERVERS * SERVER_NUMBERS
                );
                assert!(position.numbers.iter().all(|n| (-4.0..=4.0).contains(n)));
                let fits = |placed: &Placed| usize::from(placed.place) < places;
                assert!(position.cards.iter().all(fits));
                seen += 1;
            });
            assert!(seen > 50);
        }
    }
}
