//! Dealing again what a player cannot see.

use crate::rng::Rng;
use crate::state::State;
use crate::{Card, CardDef, CardType, Counter, ObjectId, Side, cards};

/// A player's own idea of what the cards it cannot see are, for one imagined
/// game. `dice` gives another number from 0 up to 1 each time.
pub trait Hunch {
    /// What a facedown card on the table is. `suits` says whether the rules
    /// allow a card there, or make it likely.
    fn facedown(
        &mut self,
        card: ObjectId,
        suits: &dyn Fn(&CardDef) -> bool,
        dice: &mut dyn FnMut() -> f32,
    ) -> &'static CardDef;

    /// What this many of the opponent's cards anywhere else are, in any order.
    /// This is asked last.
    fn elsewhere(&mut self, count: usize, dice: &mut dyn FnMut() -> f32) -> Vec<&'static CardDef>;
}

/// A facedown card on the table, which could only be some kinds of card.
pub struct Facedown<'a> {
    card: &'a mut Card,
    ice: bool,
    advanced: bool,
    central: bool,
}

impl Facedown<'_> {
    fn could_be(&self, def: &CardDef) -> bool {
        match def.card_type {
            CardType::Ice { .. } => self.ice,
            CardType::Agenda { .. } | CardType::Asset { .. } => !self.ice && !self.central,
            CardType::Upgrade { .. } => !self.ice,
            _ => false,
        }
    }

    /// Few cards that cannot be advanced have counters on them, but Seamless
    /// Launch puts them on anything.
    fn is_likely(&self, def: &CardDef) -> bool {
        self.could_be(def) && (!self.advanced || def.is_advanceable())
    }
}

impl State {
    /// Shuffles whatever `viewer` cannot see between the places it could be.
    /// Every object keeps its id and only what it is changes, so nothing that
    /// refers to a card goes astray.
    ///
    /// `fill` fills the places where the opponent's cards are: those on the
    /// table, and those anywhere else.
    pub fn redeal(
        &mut self,
        viewer: Side,
        seed: u64,
        fill: impl FnOnce(&mut Rng, Vec<Facedown>, Vec<&mut Card>),
    ) {
        let mut rng = Rng::new(seed);
        self.rng = Rng::new(seed ^ 0x9e37_79b9_7f4a_7c15);
        let accessed: Vec<ObjectId> = self
            .breach
            .as_ref()
            .map(|breach| breach.accessed.iter().map(|a| a.card.id).collect())
            .unwrap_or_default();
        let revealed: Vec<ObjectId> = self.revealed.iter().map(|card| card.id).collect();
        let hidden =
            |card: &&mut Card| !accessed.contains(&card.id) && !revealed.contains(&card.id);

        let looking = self.looking.filter(|looking| looking.by == viewer);
        let seen = |deck| {
            let looking = looking.filter(|looking| looking.deck == deck);
            looking.map_or(0, |looking| looking.cards)
        };
        let deck = self.players[viewer]
            .deck
            .iter_mut()
            .rev()
            .skip(seen(viewer));
        deal(&mut rng, Vec::new(), deck.filter(hidden).collect());
        let opponent = &mut self.players[viewer.opponent()];
        let discard = opponent.discard.iter_mut().filter(|card| !card.faceup);
        let deck = opponent.deck.iter_mut().rev().skip(seen(viewer.opponent()));
        let anywhere = deck.chain(&mut opponent.hand);
        let anywhere = anywhere.chain(discard.map(|discarded| &mut discarded.card));
        let hosted = self.hosted.iter_mut();
        let hosted = hosted.filter(|h| !h.faceup && h.card.def.side != viewer);
        let anywhere = anywhere.chain(hosted.map(|hosted| &mut hosted.card));
        let anywhere = anywhere.filter(hidden).collect();
        let mut table = Vec::new();
        if viewer == Side::Runner {
            for server in &mut self.servers {
                let central = !server.id.is_remote();
                let ice = server.ice.iter_mut().map(|installed| (installed, true));
                let root = server.root.iter_mut().map(|installed| (installed, false));
                for (installed, ice) in ice.chain(root) {
                    let id = installed.card.id;
                    if installed.is_faceup() || accessed.contains(&id) || revealed.contains(&id) {
                        continue;
                    }
                    table.push(Facedown {
                        advanced: installed.counters[Counter::Advancement] > 0,
                        card: &mut installed.card,
                        ice,
                        central,
                    });
                }
            }
        }
        fill(&mut rng, table, anywhere);
        if viewer == Side::Runner && self.other_side.is_some() {
            let front = self.players[Side::Corp].identity.def.id;
            let backs = cards::all()
                .iter()
                .filter(|card| card.back && (card.other_side == Some(front) || card.id == front));
            let mut backs: Vec<_> = backs.map(|card| card.id).collect();
            rng.shuffle(&mut backs);
            self.other_side = backs.first().copied();
        }
    }
}

/// Fills these places with what a player thinks is there.
pub fn deal_by_hunch(
    rng: &mut Rng,
    table: Vec<Facedown>,
    anywhere: Vec<&mut Card>,
    hunch: &mut dyn Hunch,
) {
    for place in table {
        let id = place.card.id;
        let any_likely = cards::all().iter().any(|def| place.is_likely(def));
        let suits = |def: &CardDef| match any_likely {
            true => place.is_likely(def),
            false => place.could_be(def),
        };
        place.card.def = hunch.facedown(id, &suits, &mut || rng.fraction());
    }
    let mut pool = hunch.elsewhere(anywhere.len(), &mut || rng.fraction());
    assert_eq!(pool.len(), anywhere.len(), "every place needs a card");
    rng.shuffle(&mut pool);
    for (card, def) in anywhere.into_iter().zip(pool) {
        card.def = def;
    }
}

/// Deals the cards in all these places out again. The roots of central servers
/// are filled first, because only upgrades suit them. Everything else on the
/// table suits every card that they do, so it always works out.
pub fn deal(rng: &mut Rng, mut table: Vec<Facedown>, anywhere: Vec<&mut Card>) {
    let places = table.iter().map(|place| place.card.def);
    let mut pool: Vec<_> = places.chain(anywhere.iter().map(|card| card.def)).collect();
    // Sorted first, so that where the cards really are leaves no trace.
    pool.sort_by_key(|def| def.id);
    rng.shuffle(&mut pool);
    table.sort_by_key(|place| (place.ice || !place.central, !place.advanced));
    for place in table {
        let likely = pool.iter().position(|def| place.is_likely(def));
        let suits = likely.or_else(|| pool.iter().position(|def| place.could_be(def)));
        place.card.def = pool.swap_remove(suits.expect("the cards there now would do"));
    }
    for (card, def) in anywhere.into_iter().zip(pool) {
        card.def = def;
    }
}
