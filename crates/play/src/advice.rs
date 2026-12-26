//! A network that says which choice looks best, from what the player who has to
//! choose can see.
//!
//! It sees less than the network in [`crate::net`], which judges imagined games
//! in which nothing is hidden: here a facedown card of the other side's is only
//! an unknown card. So a player who goes by it in an imagined game can be fooled
//! there too.
//!
//! `examples/advice.rs` writes down what players chose, and
//! `tools/train_advice.py` learns from that.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use icebreach_engine::{
    Candidate, Card, CardDef, Choice, Cost, Counter, Decision, DecisionKind, Deck, Destination,
    Event, Game, InstalledView, ObjectId, ServerId, ServerView, Side, View, cards,
};
use serde::Deserialize;

use crate::net::{
    Layer, Layers, NetError, Placed, add, cut_off_below_zero, number, numbers_after_heading,
};
use crate::scoreboard::Player;

/// Places cards can be that are not in or in front of a server.
const PLACES: usize = 12;
/// Places in and in front of each server.
const PLACES_BY_SERVER: usize = 7;
/// Numbers about each server besides its cards.
const SERVER_NUMBERS: usize = 8;
/// Servers told apart. Any more count as part of the last.
const SERVERS: usize = 10;
/// Numbers about the whole table and the question.
const TABLE_NUMBERS: usize = 46;
/// Numbers about each option.
const OPTION_NUMBERS: usize = 9;
/// Kinds of option.
const KINDS: usize = 40;
/// What stands for no card or no server.
pub const NONE: u16 = u16::MAX;

/// The number that stands for a card whose face cannot be seen.
fn unknown() -> u16 {
    cards::all().len() as u16
}

/// A question as the network sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// Numbers about the whole table, and then about each server.
    pub numbers: Vec<f32>,
    /// Every card in view.
    pub cards: Vec<Placed>,
    /// The card that asks, or [`NONE`].
    pub asked_by: u16,
    /// What can be answered, in the order of the decision's options.
    pub options: Vec<Offer>,
}

/// An option as the network sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offer {
    /// What kind it is.
    pub kind: u16,
    /// The card it is about, or [`NONE`].
    pub card: u16,
    /// The card that goes on, or [`NONE`].
    pub on: u16,
    /// Where on the table that is, or [`NONE`].
    pub server: u16,
    /// Everything else about it.
    pub numbers: [f32; OPTION_NUMBERS],
}

/// What the training script has to know about how a [`Question`] is laid out.
#[must_use]
pub const fn layout() -> [usize; 7] {
    [
        TABLE_NUMBERS,
        PLACES,
        SERVERS,
        PLACES_BY_SERVER,
        SERVER_NUMBERS,
        KINDS,
        OPTION_NUMBERS,
    ]
}

/// A card on the table or in hand that an option can be about.
#[derive(Clone, Copy)]
struct Found {
    /// None if only its back can be seen.
    def: Option<&'static CardDef>,
    server: Option<usize>,
    ice: bool,
    faceup: bool,
    advanced: u32,
}

impl Question {
    /// This decision as the player who has to make it sees it. `view` is theirs,
    /// and so is the deck.
    #[must_use]
    pub fn new(view: &View, deck: &Deck, decision: &Decision) -> Self {
        let mut question = Self {
            numbers: Vec::with_capacity(TABLE_NUMBERS + SERVERS * SERVER_NUMBERS),
            cards: Vec::with_capacity(80),
            asked_by: decision
                .asked_by
                .map_or(NONE, |asked| number(asked.card.def)),
            options: Vec::with_capacity(decision.options.len()),
        };
        question.count_table(view, decision);
        let found = question.place_cards(view, deck);
        let credits = view.own.credits;
        let options = decision.options.iter();
        question.options = options
            .map(|choice| offer(choice, &found, view, credits))
            .collect();
        question
    }

    fn count_table(&mut self, view: &View, decision: &Decision) {
        let is = |is: bool| f32::from(u8::from(is));
        let corp = decision.side == Side::Corp;
        let (own, other) = (&view.own, &view.opponent);
        let mut credits = |credits: u32| {
            let credits = credits as f32;
            let few = [credits.min(6.0) / 6.0, credits.min(20.0) / 20.0];
            self.numbers.extend(few);
        };
        credits(own.credits);
        credits(other.credits);
        credits(view.funds);
        let kind = match decision.kind {
            DecisionKind::Action => 0,
            DecisionKind::Window => 1,
            DecisionKind::Target | DecisionKind::Search => 2,
            DecisionKind::Install | DecisionKind::Play => 3,
            DecisionKind::Trigger => 4,
            DecisionKind::Option | DecisionKind::Pay => 5,
            DecisionKind::JackOut => 6,
            DecisionKind::Rez | DecisionKind::Score => 7,
            DecisionKind::Discard | DecisionKind::TrashFromHand => 8,
            DecisionKind::Server | DecisionKind::Root | DecisionKind::NameServer => 9,
            DecisionKind::Access | DecisionKind::TrashAccessed | DecisionKind::Steal => 10,
            DecisionKind::Mulligan => 11,
            _ => 12,
        };
        self.numbers.extend((0..13).map(|at| is(at == kind)));
        let run = view.run.as_ref();
        self.numbers.extend([
            is(corp),
            is(view.active == decision.side),
            own.clicks.min(6) as f32 / 3.0,
            other.clicks.min(6) as f32 / 3.0,
            own.points as f32 / 7.0,
            other.points as f32 / 7.0,
            is(own.points_to_win.saturating_sub(own.points) <= 3),
            is(other.points_to_win.saturating_sub(other.points) <= 3),
            own.hand.len() as f32 / 5.0,
            other.hand_size as f32 / 5.0,
            is(other.hand_size < 3),
            own.deck_size as f32 / 45.0,
            other.deck_size as f32 / 45.0,
            own.maximum_hand_size as f32 / 5.0,
            view.tags.min(6) as f32 / 3.0,
            is(view.tags > 0),
            view.core_damage as f32 / 3.0,
            view.bad_publicity.min(6) as f32 / 3.0,
            view.memory_used as f32 / 4.0,
            view.memory_limit as f32 / 4.0,
            view.turn.min(60) as f32 / 30.0,
            view.turn.min(6) as f32 / 6.0,
            is(run.is_some()),
            run.map_or(0.0, |run| run.ice_ahead as f32 / 2.0),
            is(run.is_some_and(|run| run.encounter.is_some())),
            is(run.is_some_and(|run| run.successful)),
            other.facedown_discards.min(6) as f32 / 3.0,
        ]);
        debug_assert_eq!(self.numbers.len(), TABLE_NUMBERS);
        let by_server = SERVERS * SERVER_NUMBERS;
        self.numbers.resize(TABLE_NUMBERS + by_server, 0.0);
    }

    fn place_cards(&mut self, view: &View, deck: &Deck) -> HashMap<ObjectId, Found> {
        let mut found = HashMap::new();
        let own = &view.own;
        let accessing = view.accessing.and_then(|card| card.known);
        let looked_at: Vec<Card> = own
            .searching
            .iter()
            .chain(&view.revealed)
            .copied()
            .collect();
        let accessing: Vec<Card> = accessing.into_iter().collect();
        for (place, cards) in [
            &vec![own.identity],
            &vec![view.opponent.identity],
            &own.hand,
            &own.discard,
            &view.opponent.discard,
            &own.score_area,
            &view.opponent.score_area,
            &looked_at,
            &accessing,
        ]
        .into_iter()
        .enumerate()
        {
            for card in cards {
                self.place(place, Some(card.def), 1.0);
                found.entry(card.id).or_insert(Found {
                    def: Some(card.def),
                    server: None,
                    ice: false,
                    faceup: true,
                    advanced: 0,
                });
            }
        }
        for card in &view.rig {
            let def = card.card.known.map(|card| card.def);
            let counters = card.counters[Counter::Virus]
                + card.counters[Counter::Power]
                + card.counters[Counter::Credit];
            self.place(9, def, 1.0);
            self.place(10, def, counters.min(12) as f32 / 3.0);
            found.insert(card.card.id, seen(card, None, false));
        }
        for (id, copies) in &deck.cards {
            if let Some(def) = cards::find(id) {
                self.place(11, Some(def), *copies as f32 / 3.0);
            }
        }
        for (at, server) in view.servers.iter().enumerate() {
            self.count_server(at.min(SERVERS - 1), server, view, &mut found);
        }
        found
    }

    fn count_server(
        &mut self,
        at: usize,
        server: &ServerView,
        view: &View,
        found: &mut HashMap<ObjectId, Found>,
    ) {
        let (mut hosted, mut advanced) = (0, 0);
        for (first, ice, installed) in [(0, true, &server.ice), (3, false, &server.root)] {
            for card in installed {
                let def = card.card.known.map(|card| card.def);
                let kind = match (card.faceup, def) {
                    (true, _) => 0,
                    (false, Some(_)) => 1,
                    (false, None) => 2,
                };
                let place = PLACES + at * PLACES_BY_SERVER;
                self.place(place + first + kind, def, 1.0);
                let counters = card.counters[Counter::Advancement];
                self.place(place + 6, def, counters.min(8) as f32 / 2.0);
                hosted += card.counters[Counter::Credit];
                advanced += counters;
                found.insert(card.card.id, seen(card, Some(at), ice));
            }
        }
        let is_run = view.run.as_ref().is_some_and(|run| run.server == server.id);
        let numbers = &mut self.numbers[TABLE_NUMBERS + at * SERVER_NUMBERS..][..SERVER_NUMBERS];
        numbers[kind_of(server.id)] = 1.0;
        numbers[4] += server.ice.len() as f32 / 3.0;
        numbers[5] += hosted.min(20) as f32 / 10.0;
        numbers[6] += advanced.min(8) as f32 / 4.0;
        numbers[7] += f32::from(u8::from(is_run));
    }

    fn place(&mut self, place: usize, def: Option<&CardDef>, count: f32) {
        if count > 0.0 {
            self.cards.push(Placed {
                card: def.map_or_else(unknown, number),
                place: place as u8,
                count,
            });
        }
    }
}

fn kind_of(server: ServerId) -> usize {
    match server {
        ServerId::Hq => 0,
        ServerId::Rd => 1,
        ServerId::Archives => 2,
        ServerId::Remote(_) => 3,
    }
}

fn seen(card: &InstalledView, server: Option<usize>, ice: bool) -> Found {
    Found {
        def: card.card.known.map(|card| card.def),
        server,
        ice,
        faceup: card.faceup,
        advanced: card.counters[Counter::Advancement],
    }
}

/// What a choice is about.
#[derive(Default)]
struct About {
    card: Option<ObjectId>,
    on: Option<ObjectId>,
    server: Option<ServerId>,
    new_remote: bool,
    /// Which ability, option or subroutine.
    which: usize,
    amount: u32,
}

fn about(choice: &Choice) -> (u16, About) {
    let card = |card: ObjectId| About {
        card: Some(card),
        ..About::default()
    };
    let which = |card: ObjectId, which: usize| About {
        card: Some(card),
        which,
        ..About::default()
    };
    let amount = |amount: u32| About {
        amount,
        ..About::default()
    };
    let to = |card: ObjectId, at: Destination| {
        let about = About {
            card: Some(card),
            ..About::default()
        };
        match at {
            Destination::Server(server) => About {
                server: Some(server),
                ..about
            },
            Destination::NewRemote => About {
                new_remote: true,
                ..about
            },
            Destination::On(on) => About {
                on: Some(on),
                ..about
            },
            Destination::Rig => about,
        }
    };
    let server = |server: ServerId| About {
        server: Some(server),
        ..About::default()
    };
    let nothing = About::default();
    match *choice {
        Choice::Keep => (0, nothing),
        Choice::Mulligan => (1, nothing),
        Choice::GainCredit => (2, nothing),
        Choice::Draw => (3, nothing),
        Choice::Name(_) => (4, nothing),
        Choice::Play(id) => (5, card(id)),
        Choice::EndTurn => (6, nothing),
        Choice::Discard(id) => (7, card(id)),
        Choice::Install { card, at } => (8, to(card, at)),
        Choice::InstallFaceup { card, at } => (9, to(card, at)),
        Choice::RemoveTag => (10, nothing),
        Choice::TrashResource(id) => (11, card(id)),
        Choice::Purge => (12, nothing),
        Choice::Advance(id) => (13, card(id)),
        Choice::Use { card, ability } => (14, which(card, ability)),
        Choice::Prevent(id) => (15, card(id)),
        Choice::Trash(id) => (16, card(id)),
        Choice::Done => (17, nothing),
        Choice::Rez(id) => (18, card(id)),
        Choice::RezWith { card: id, .. } => (19, card(id)),
        Choice::Forfeit(id) => (20, card(id)),
        Choice::Score(id) => (21, card(id)),
        Choice::Trigger(id) => (22, card(id)),
        Choice::Target(id) => (23, card(id)),
        Choice::Option(at) => (
            24,
            About {
                which: at,
                ..nothing
            },
        ),
        Choice::Run(id) => (25, server(id)),
        Choice::UsePaid { card, ability } => (26, which(card, ability)),
        Choice::Resolve { card, subroutine } => (27, which(card, subroutine)),
        Choice::RemoveTags(tags) => (28, amount(tags)),
        Choice::Break(at) => (
            29,
            About {
                which: at,
                ..nothing
            },
        ),
        Choice::JackOut => (30, nothing),
        Choice::Continue => (31, nothing),
        Choice::Pay(cost) => (32, amount(credits_in(cost))),
        Choice::PayFromCard { card: id, credits } => (
            33,
            About {
                amount: credits,
                ..card(id)
            },
        ),
        Choice::Access(Candidate::Card(id)) => (34, card(id)),
        Choice::Access(_) => (34, nothing),
        Choice::HostInstead { card: id, on } => (
            35,
            About {
                on: Some(on),
                ..card(id)
            },
        ),
        Choice::Bid(credits) => (36, amount(credits)),
        Choice::TrashAccessed | Choice::Steal => (37, nothing),
        Choice::TrashAccessedWith(id) => (38, card(id)),
        Choice::Server(id) => (25, server(id)),
        Choice::Pass => (39, nothing),
    }
}

const fn credits_in(cost: Cost) -> u32 {
    match cost {
        Cost::Credits(credits) => credits,
        _ => 0,
    }
}

fn offer(choice: &Choice, found: &HashMap<ObjectId, Found>, view: &View, credits: u32) -> Offer {
    let (kind, about) = about(choice);
    let find = |id: Option<ObjectId>| id.and_then(|id| found.get(&id));
    let numbered =
        |found: Option<&Found>| found.map_or(NONE, |found| found.def.map_or_else(unknown, number));
    let (card, on) = (find(about.card), find(about.on));
    let going = about.server.and_then(|id| {
        let at = view.servers.iter().position(|server| server.id == id);
        at.map(|at| at.min(SERVERS - 1))
    });
    let place = going.or_else(|| on?.server).or_else(|| card?.server);
    let is = |is: bool| f32::from(u8::from(is));
    let cost = card.and_then(|card| card.def).map_or(0, |def| def.cost);
    let advanced = card.map_or(0, |card| card.advanced);
    Offer {
        kind,
        card: numbered(card),
        on: numbered(on),
        server: place.map_or(NONE, |at| at as u16),
        numbers: [
            cost.min(12) as f32 / 6.0,
            (credits as f32 - cost as f32).clamp(-6.0, 6.0) / 6.0,
            advanced.min(8) as f32 / 4.0,
            is(card.is_some_and(|card| card.faceup)),
            is(card.is_some_and(|card| card.ice)),
            about.which.min(6) as f32 / 2.0,
            is(about.new_remote),
            about.amount.min(12) as f32 / 6.0,
            is(card.is_some_and(|card| card.def.is_some_and(CardDef::is_ice))),
        ],
    }
}

/// The first line of the file, which numbers follow.
#[derive(Deserialize)]
struct Heading {
    cards: Vec<String>,
    layout: [usize; 7],
    /// Numbers for each card.
    width: usize,
    /// The sizes of what comes out of each layer.
    server: usize,
    hidden: [usize; 2],
    option: usize,
}

/// What a trained network has learned about choosing.
#[derive(Clone, Debug)]
pub struct Adviser {
    /// Numbers for each card, by its number, and then for one that is unknown.
    cards: Vec<f32>,
    width: usize,
    server: Layer,
    hidden: Layers,
    option: Layer,
    last: Layer,
}

impl Adviser {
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
        let [first, second] = heading.hidden;
        let table = PLACES * width + heading.server + TABLE_NUMBERS;
        let about_option = second + KINDS + 3 * width + heading.server + OPTION_NUMBERS;
        let server = [PLACES_BY_SERVER * width + SERVER_NUMBERS, heading.server];
        let hidden = [table, first, second];
        let option = [about_option, heading.option];
        let last = [heading.option, 1];
        let known = (heading.cards.len() + 1) * width;
        let layers = [&server[..], &hidden, &option, &last];
        let expected = known + layers.map(Layers::count).iter().sum::<usize>();
        if numbers.len() != expected {
            let found = numbers.len();
            return Err(NetError::Size { found, expected });
        }
        let (known, rest) = numbers.split_at(known);
        let (known, nothing_known) = known.split_at(heading.cards.len() * width);
        let known: HashMap<&str, &[f32]> = heading
            .cards
            .iter()
            .map(String::as_str)
            .zip(known.chunks_exact(width))
            .collect();
        let mut cards = Vec::new();
        for def in cards::all() {
            let card = known.get(def.id).ok_or(NetError::UnknownCard(def.id))?;
            cards.extend_from_slice(card);
        }
        cards.extend_from_slice(nothing_known);
        let mut rest = rest.iter().copied();
        Ok(Self {
            cards,
            width,
            server: Layer::read(&mut rest, server[0], server[1]),
            hidden: Layers::take(&mut rest, &hidden),
            option: Layer::read(&mut rest, option[0], option[1]),
            last: Layer::read(&mut rest, last[0], last[1]),
        })
    }

    /// The one that comes with the game.
    #[must_use]
    pub fn ours() -> Arc<Self> {
        static OURS: LazyLock<Arc<Adviser>> = LazyLock::new(|| {
            let adviser = Adviser::read(include_bytes!("../nets/advice.bin"));
            Arc::new(adviser.expect("it was trained for this version of the game"))
        });
        Arc::clone(&OURS)
    }

    fn card(&self, card: u16) -> &[f32] {
        &self.cards[usize::from(card) * self.width..][..self.width]
    }

    /// How good each option looks, in their order. Only how they compare means
    /// anything: they are what a chance is a power of e of.
    #[must_use]
    pub fn scores(&self, question: &Question) -> Vec<f32> {
        let width = self.width;
        let mut table = vec![0.0; PLACES * width];
        let by_server = PLACES_BY_SERVER * width + SERVER_NUMBERS;
        let mut servers = vec![0.0; SERVERS * by_server];
        for placed in &question.cards {
            let place = usize::from(placed.place);
            let to = match place.checked_sub(PLACES) {
                None => &mut table[place * width..],
                Some(place) => {
                    let (server, place) = (place / PLACES_BY_SERVER, place % PLACES_BY_SERVER);
                    &mut servers[server * by_server + place * width..]
                }
            };
            add(&mut to[..width], self.card(placed.card), placed.count);
        }
        let (numbers, about_servers) = question.numbers.split_at(TABLE_NUMBERS);
        let size = self.server.outputs();
        let mut all = vec![0.0; size];
        let mut each = vec![0.0; SERVERS * size];
        let about_servers = about_servers.as_chunks::<SERVER_NUMBERS>().0;
        let there = servers.chunks_exact_mut(by_server).zip(about_servers);
        for ((server, numbers), out) in there.zip(each.chunks_exact_mut(size)) {
            // One that is not there is none of the kinds.
            if numbers[..4].iter().all(|number| *number == 0.0) {
                continue;
            }
            server[by_server - SERVER_NUMBERS..].copy_from_slice(numbers);
            let mut server = self.server.apply(server);
            cut_off_below_zero(&mut server);
            add(&mut all, &server, 1.0);
            out.copy_from_slice(&server);
        }
        table.extend(all);
        table.extend(numbers);
        let mut table = self.hidden.apply(&table);
        cut_off_below_zero(&mut table);
        // Every option shares what the question adds up to.
        let state = table.len();
        let mut input = vec![0.0; state + KINDS + 3 * width + size + OPTION_NUMBERS];
        input[..state].copy_from_slice(&table);
        let asked = state + KINDS + 2 * width;
        if question.asked_by != NONE {
            input[asked..][..width].copy_from_slice(self.card(question.asked_by));
        }
        let shared = self.option.apply(&input);
        input[..state].fill(0.0);
        input[asked..][..width].fill(0.0);
        let options = question.options.iter().map(|offer| {
            input[state..].fill(0.0);
            input[state + usize::from(offer.kind)] = 1.0;
            for (at, card) in [(0, offer.card), (1, offer.on)] {
                if card != NONE {
                    let to = &mut input[state + KINDS + at * width..][..width];
                    to.copy_from_slice(self.card(card));
                }
            }
            if offer.server != NONE {
                let from = &each[usize::from(offer.server) * size..][..size];
                input[asked + width..][..size].copy_from_slice(from);
            }
            input[asked + width + size..].copy_from_slice(&offer.numbers);
            let mut inner = shared.clone();
            self.option.add_to(&mut inner, &input);
            cut_off_below_zero(&mut inner);
            self.last.apply(&inner)[0]
        });
        options.collect()
    }
}

/// Whether the network is asked about a decision. The others are dull, or need
/// arithmetic more than judgement.
///
/// Nor is it asked which subroutine to resolve: two pieces of ice that resolve
/// each other's can go round for ever, and the Corp has to end that [10.1.6].
///
/// Nor how to get past a piece of ice, which takes many steps that are no good
/// without each other. The practice Runner already finds the cheapest way.
///
/// `view` is that of the player who has to decide.
#[must_use]
pub fn is_for_advice(decision: &Decision, view: &View) -> bool {
    let is_dull = matches!(
        decision.kind,
        DecisionKind::Name
            | DecisionKind::Bid
            | DecisionKind::Trace { .. }
            | DecisionKind::Break
            | DecisionKind::Subroutine
            | DecisionKind::SplitPayment
            | DecisionKind::PayAsMany
            | DecisionKind::MakeRoom
    );
    let at_ice = || view.run.as_ref().is_some_and(|run| run.encounter.is_some());
    let is_breaking =
        decision.kind == DecisionKind::Window && decision.side == Side::Runner && at_ice();
    !is_dull && decision.options.len() > 1 && !is_breaking
}

impl Adviser {
    /// How good each option of the game's decision looks, if it is one to give
    /// advice on.
    fn look_at(&self, game: &Game) -> Option<Vec<f32>> {
        let decision = game.decision()?;
        let view = game.view(decision.side);
        if !is_for_advice(decision, &view) {
            return None;
        }
        let deck = match decision.side {
            Side::Corp => &game.setup().corp,
            Side::Runner => &game.setup().runner,
        };
        let question = Question::new(&view, deck, decision);
        Some(self.scores(&question))
    }

    /// The choice that looks best to the player who has to make this one, if it
    /// is one to give advice on.
    #[must_use]
    pub fn best(&self, game: &Game) -> Option<Choice> {
        let scores = self.look_at(game)?.into_iter();
        let options = &game.decision()?.options;
        let best = scores.zip(options).max_by(|(a, _), (b, _)| a.total_cmp(b));
        best.map(|(_, choice)| *choice)
    }

    /// How likely it would be to make each choice, in the order of the options,
    /// if it is a decision to give advice on.
    #[must_use]
    pub fn shares(&self, game: &Game) -> Option<Vec<f32>> {
        Some(shares(&self.look_at(game)?))
    }

    /// A choice made by lot, the likelier the better it looks. `dice` is from 0
    /// to 1.
    #[must_use]
    pub fn by_lot(&self, game: &Game, dice: f32) -> Option<Choice> {
        let chosen = draw(&self.shares(game)?, dice);
        Some(game.decision()?.options[chosen])
    }
}

/// How likely each option is to be chosen that looks this good.
#[must_use]
pub fn shares(scores: &[f32]) -> Vec<f32> {
    let most = scores.iter().copied().fold(f32::MIN, f32::max);
    let shares: Vec<f32> = scores.iter().map(|score| (score - most).exp()).collect();
    let all: f32 = shares.iter().sum();
    shares.iter().map(|share| share / all).collect()
}

/// Which of these is drawn. `dice` is from 0 to 1.
#[must_use]
pub fn draw(shares: &[f32], mut dice: f32) -> usize {
    let drawn = shares.iter().position(|share| {
        dice -= share;
        dice < 0.0
    });
    drawn.unwrap_or(shares.len() - 1)
}

/// A player who takes the advice, and otherwise does what another would.
#[derive(Clone, Debug)]
pub struct Advised<P> {
    /// Who gives it.
    pub adviser: Arc<Adviser>,
    /// The other.
    pub otherwise: P,
}

impl<P: Player> Player for Advised<P> {
    fn answer(&mut self, game: &Game) -> Option<Choice> {
        // The other may be keeping track of something.
        let usual = self.otherwise.answer(game)?;
        Some(self.adviser.best(game).unwrap_or(usual))
    }

    fn saw(&mut self, event: &Event) {
        self.otherwise.saw(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decks::Matchup;
    use crate::scoreboard::play_and_tell;
    use crate::{Runner, Scripted};

    /// If the other side had other cards, the question would be the same.
    #[test]
    fn a_question_only_has_what_the_player_can_see() {
        let setup = Matchup::ANARCH_AGAINST_WEYLAND.setup(3);
        let (mut asked, mut seed) = (0, 0);
        play_and_tell(setup, &mut Scripted, &mut Runner::default(), |game, _| {
            let Some(decision) = game
                .decision()
                .filter(|it| is_for_advice(it, &game.view(it.side)))
            else {
                return;
            };
            let deck = &game.setup().corp;
            let question = |game: &Game| Question::new(&game.view(decision.side), deck, decision);
            let mut one = question(game);
            seed += 1;
            let mut other = question(&game.imagine(seed));
            // Cards in the player's own piles may come in another order.
            for question in [&mut one, &mut other] {
                question.cards.sort_by_key(|card| (card.place, card.card));
            }
            assert_eq!(one, other);
            assert_eq!(one.options.len(), decision.options.len());
            asked += 1;
        });
        assert!(asked > 50, "only {asked} questions");
    }
}
