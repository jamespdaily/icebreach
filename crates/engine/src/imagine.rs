//! Dealing again what a player cannot see.

use crate::rng::Rng;
use crate::state::State;
use crate::{Card, CardDef, CardType, ObjectId, Side};

/// A facedown card on the table, which could only be some kinds of card.
struct Facedown<'a> {
    card: &'a mut Card,
    ice: bool,
    advanced: bool,
    central: bool,
}

impl Facedown<'_> {
    fn could_be(&self, def: &CardDef) -> bool {
        let fits = match def.card_type {
            CardType::Ice { .. } => self.ice,
            CardType::Agenda { .. } | CardType::Asset { .. } => !self.ice && !self.central,
            CardType::Upgrade { .. } => !self.ice,
            _ => false,
        };
        fits && (!self.advanced || def.is_advanceable())
    }
}

impl State {
    /// Shuffles whatever `viewer` cannot see between the places it could be.
    /// Every object keeps its id and only what it is changes, so nothing that
    /// refers to a card goes astray.
    pub fn redeal(&mut self, viewer: Side, seed: u64) {
        let mut rng = Rng::new(seed);
        self.rng = Rng::new(seed ^ 0x9e37_79b9_7f4a_7c15);
        let breach = self.run.as_ref().and_then(|run| run.breach.as_ref());
        let accessed: Vec<ObjectId> = breach
            .map(|breach| breach.accessed.iter().map(|a| a.card.id).collect())
            .unwrap_or_default();
        let hidden = |card: &&mut Card| !accessed.contains(&card.id);

        if self.searching != Some(viewer) {
            let deck = self.players[viewer].deck.iter_mut();
            deal(&mut rng, Vec::new(), deck.filter(hidden).collect());
        }
        let opponent = &mut self.players[viewer.opponent()];
        let discard = opponent.discard.iter_mut().filter(|card| !card.faceup);
        let anywhere = opponent.deck.iter_mut().chain(&mut opponent.hand);
        let anywhere = anywhere.chain(discard.map(|discarded| &mut discarded.card));
        let anywhere = anywhere.filter(hidden).collect();
        let mut table = Vec::new();
        if viewer == Side::Runner {
            for server in &mut self.servers {
                let central = !server.id.is_remote();
                let ice = server.ice.iter_mut().map(|installed| (installed, true));
                let root = server.root.iter_mut().map(|installed| (installed, false));
                for (installed, ice) in ice.chain(root) {
                    if installed.is_faceup() || accessed.contains(&installed.card.id) {
                        continue;
                    }
                    table.push(Facedown {
                        advanced: installed.advancement > 0,
                        card: &mut installed.card,
                        ice,
                        central,
                    });
                }
            }
        }
        deal(&mut rng, table, anywhere);
    }
}

/// Deals the cards in all these places out again. The places that few cards
/// suit are filled first, which are those with advanced cards and the roots of
/// central servers. Nothing suits both of these, so it always works out.
fn deal(rng: &mut Rng, mut table: Vec<Facedown>, anywhere: Vec<&mut Card>) {
    let places = table.iter().map(|place| place.card.def);
    let mut pool: Vec<_> = places.chain(anywhere.iter().map(|card| card.def)).collect();
    // Sorted first, so that where the cards really are leaves no trace.
    pool.sort_by_key(|def| def.id);
    rng.shuffle(&mut pool);
    table.sort_by_key(|place| !(place.advanced || place.central && !place.ice));
    for place in table {
        let suits = pool.iter().position(|def| place.could_be(def));
        place.card.def = pool.swap_remove(suits.expect("the cards there now would do"));
    }
    for (card, def) in anywhere.into_iter().zip(pool) {
        card.def = def;
    }
}
