//! Picking cards, and what is then done to them.

use super::effects::Context;
use super::{Frame, Position};
use crate::ability::{Amount, Do, Filter, Install, Pick, Price, Where, Zone};
use crate::cards;
use crate::happening::Happening;
use crate::server::Server;
use crate::state::{Looking, State};
use crate::{
    Card, CardDef, CardType, Choice, DecisionKind, Destination, Effect, Event, ObjectId, Pile, Side,
};

impl Position {
    /// Asks for one card at a time, then does what is to be done with them.
    pub(super) fn pick_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        pick: &'static Pick,
        chosen: Vec<ObjectId>,
        events: &mut Vec<Event>,
    ) {
        self.look_through(&pick.from, context.side);
        let exactly = pick.exactly.map(|count| Amount::Each(1, count));
        let exactly = exactly.map(|amount| self.cards(amount, context));
        let at_least = exactly.unwrap_or(pick.at_least);
        let mut options = if chosen.len() < exactly.unwrap_or(pick.at_most) {
            self.to_pick_from(pick, context)
        } else {
            Vec::new()
        };
        let names = options.iter().filter(|card| chosen.contains(&card.id));
        let names: Vec<&str> = names.map(|card| card.def.id).collect();
        options.retain(|card| {
            !chosen.contains(&card.id) && !(pick.distinct && names.contains(&card.def.id))
        });
        if let (Do::Arrange, [last]) = (pick.then, &options[..]) {
            let chosen: Vec<_> = chosen.into_iter().chain([last.id]).collect();
            self.finish_pick(pick, &chosen, context, events);
            return;
        }
        if options.is_empty() {
            self.finish_pick(pick, &chosen, context, events);
            return;
        }
        let stop = (chosen.len() >= at_least).then_some(if chosen.is_empty() {
            Choice::Pass
        } else {
            Choice::Done
        });
        let options = options.into_iter().map(|card| Choice::Target(card.id));
        let options = options.chain(stop).collect();
        self.frames.push(Frame::Pick {
            context,
            effect,
            pick,
            chosen,
        });
        self.ask_for(
            context.source,
            effect,
            context.side,
            DecisionKind::Target,
            options,
        );
    }

    /// Everything that could be picked first.
    pub(super) fn to_pick_from(&self, pick: &Pick, context: Context) -> Vec<Card> {
        let mut options = self.candidates(&pick.from, &pick.like, context);
        if let Some(except) = pick.except.and_then(|which| self.which(which, context)) {
            options.retain(|card| card.id != except);
        }
        match pick.then {
            Do::Trash if context.side == Side::Runner => {
                options.retain(|card| !self.state.resists_trashing(*card));
            }
            Do::Attach(which) => {
                let moved = self.which(which, context);
                let host = moved.and_then(|id| self.state.host_of(id));
                options.retain(|card| Some(card.id) != host);
            }
            Do::SwapWith(which) => {
                let other = self.which(which, context);
                let there = other.is_some_and(|id| self.state.find_installed(id).is_some());
                options.retain(|card| there && Some(card.id) != other);
            }
            Do::Access { .. } => {
                options.retain(|card| !self.state.picked_accesses.contains(&card.id));
            }
            Do::SwapInFor(which) => {
                let old = self.which(which, context);
                options.retain(|card| old.is_some_and(|old| self.state.could_replace(*card, old)));
            }
            Do::MoveToAnotherRoot => {
                options.retain(|card| !self.state.other_roots(*card).is_empty());
            }
            _ => {}
        }
        options
    }

    /// Does what is to be done with the cards that were picked, and then
    /// whatever follows from that.
    pub(super) fn finish_pick(
        &mut self,
        pick: &'static Pick,
        chosen: &[ObjectId],
        context: Context,
        events: &mut Vec<Event>,
    ) {
        self.state.just_picked = chosen.len();
        let from = self.candidates(&pick.from, &pick.like, context);
        let first = from.iter().find(|card| Some(&card.id) == chosen.first());
        self.state.cost_of_picked = first.map_or(0, |card| card.def.cost);
        let is_agenda = |id: &&ObjectId| {
            let like = Context {
                it: Some(**id),
                ..context
            };
            self.it_fits(&Filter::Agenda, like)
        };
        self.state.agendas_picked = chosen.iter().filter(is_agenda).count();
        if pick.revealed {
            for id in chosen {
                self.reveal_in_place(context.side, *id, events);
            }
        }
        if let Some(first) = chosen.first()
            && !pick.after.is_empty()
        {
            let it = Some(*first);
            self.resolve(Context { it, ..context }, &pick.after);
        }
        self.do_to(pick.then, chosen, context, events);
        if searches(&pick.from) {
            self.state.looking = None;
            self.state.shuffle(context.side, events);
        } else if chosen.is_empty() && pick.then == Do::ShuffleIntoDeck {
            // Shuffling no cards into a deck still shuffles it.
            let owner = owner_of(&pick.from[0], context.side);
            self.state.shuffle(owner, events);
        }
    }

    /// The cards in these places that are like this.
    pub(super) fn candidates(&self, from: &[Zone], like: &Filter, context: Context) -> Vec<Card> {
        let state = &self.state;
        let player = &state.players[context.side];
        let discard = || player.discard.iter().map(|discarded| discarded.card);
        let mut cards = Vec::new();
        for zone in from {
            match zone {
                Zone::Installed(whose) => cards.extend(
                    state
                        .installed(*whose)
                        .filter(|installed| like.fits(installed.card, Some(installed), state.turn))
                        .map(|installed| installed.card),
                ),
                Zone::Hand => cards.extend(&player.hand),
                Zone::Discard => cards.extend(discard()),
                Zone::JustDiscarded => {
                    cards.extend(discard().filter(|card| state.just_discarded.contains(card)));
                }
                Zone::LookedAt => cards.extend(state.looked_at(context.side)),
                Zone::StolenForTags => cards.extend(
                    state.players[Side::Runner]
                        .score_area
                        .iter()
                        .filter(|agenda| agenda.def.points() == state.just_removed_tags),
                ),
                Zone::Grip => cards.extend(&state.players[Side::Runner].hand),
                Zone::Heap => {
                    let heap = state.players[Side::Runner].discard.iter();
                    cards.extend(heap.map(|discarded| discarded.card));
                }
                Zone::Deck => cards.extend(&player.deck),
                Zone::DeckJustBelow => {
                    let cause = context.cause;
                    let cause = cause.and_then(|id| self.state.in_hand_or_discard(id));
                    let price = cause.map_or(0, |cause| cause.def.cost);
                    let below = |card: &&Card| card.def.cost + 1 == price;
                    cards.extend(player.deck.iter().filter(below));
                }
                Zone::OtherRoots => {
                    let attacked = state.run.as_ref().map(|run| run.server);
                    let others = state.servers.iter();
                    let others = others.filter(|server| Some(server.id) != attacked);
                    cards.extend(others.flat_map(|server| like.among(&server.root, state.turn)));
                }
                Zone::FacedownArchives => {
                    let archives = state.players[Side::Corp].discard.iter();
                    let facedown = archives.filter(|discarded| !discarded.faceup);
                    cards.extend(facedown.map(|discarded| discarded.card));
                }
                Zone::Revealed => {
                    let mut hands = Vec::new();
                    hands.extend(&state.players[Side::Corp].hand);
                    hands.extend(&state.players[Side::Runner].hand);
                    cards.extend(hands.iter().filter(|card| state.revealed.contains(card)));
                }
                Zone::IceWhereRun => {
                    cards.extend(like.among(state.ice_where_run(context.server), state.turn));
                }
                Zone::IceWhereChosen => {
                    let mut chosen = state.chosen_servers.iter();
                    let chosen = chosen.find(|(card, _)| *card == context.source.id);
                    if let Some((_, server)) = chosen {
                        cards.extend(like.among(&state.server(*server).ice, state.turn));
                    }
                }
                Zone::ReplaceableWhereRun => {
                    let there = state.attacked().into_iter().flat_map(Server::cards);
                    let there = there.map(|installed| installed.card);
                    cards.extend(there.filter(|old| {
                        let mut hand = player.hand.iter();
                        hand.any(|card| state.could_replace(*card, old.id))
                    }));
                }
                Zone::IceElsewhere => {
                    let attacked = state.run.as_ref().map(|run| run.server);
                    let others = state.servers.iter();
                    let others = others.filter(|server| Some(server.id) != attacked);
                    cards.extend(others.flat_map(|server| like.among(&server.ice, state.turn)));
                }
                Zone::RootHere | Zone::IceHere => {
                    let here = state.last_whereabouts(context.source.id);
                    let mut servers = state.servers.iter();
                    if let Some(server) = servers.find(|server| Some(server.id) == here) {
                        let there = match zone {
                            Zone::IceHere => &server.ice,
                            _ => &server.root,
                        };
                        cards.extend(like.among(there, state.turn));
                    }
                }
                Zone::OnThis => cards.extend(state.hosted_on(context.source.id)),
                Zone::RigWithinTrashed => {
                    let rig = state.rig.iter().map(|installed| installed.card);
                    cards.extend(rig.filter(|card| card.def.cost <= state.cost_of_trashed));
                }
                Zone::CopiesOfAccessed => {
                    let accessed = &state.accessed_in_archives;
                    let copies = state.installed(Side::Corp);
                    let copies = copies.filter(|copy| accessed.contains(&copy.card.def.id));
                    let rezzed = copies
                        .filter(|copy| Filter::Rezzed.fits(copy.card, Some(copy), state.turn));
                    cards.extend(rezzed.map(|installed| installed.card));
                }
            }
        }
        cards.retain(|card| {
            state.find_installed(card.id).is_some() || like.fits(*card, None, state.turn)
        });
        if like.requires(&Filter::Advanceable) {
            cards.retain(|card| state.is_advanceable(*card));
        }
        cards
    }

    pub(super) fn do_to(
        &mut self,
        what: Do,
        cards: &[ObjectId],
        context: Context,
        events: &mut Vec<Event>,
    ) {
        let Context { side, source, .. } = context;
        if cards.is_empty() {
            return;
        }
        match what {
            Do::Choose => {}
            Do::Uncount(counter, most) => {
                for id in cards {
                    let on = self.state.counters(*id).map_or(0, |on| on[counter]);
                    if on > 0 {
                        self.spend_counters(*id, counter, on.min(most), events);
                    }
                }
            }
            Do::MoveCounter(counter, from) => {
                let from = self.which(from, context);
                for id in cards {
                    let on = from.and_then(|from| self.state.counters(from));
                    if let Some(from) = from.filter(|_| on.is_some_and(|on| on[counter] > 0)) {
                        self.spend_counters(from, counter, 1, events);
                        self.state.place(*id, counter, 1, events);
                    }
                }
            }
            Do::TurnUp => {
                self.state.turn_up(cards, events);
                self.announce(Happening::ArchivesTurnedUp(cards.len()));
            }
            Do::Claim => {
                for id in cards {
                    self.state.claim(side, *id, events);
                }
            }
            Do::Trash => {
                let installed = |id: &ObjectId| self.state.find_installed(*id).is_some();
                let (mut installed, elsewhere): (Vec<_>, Vec<_>) =
                    cards.iter().copied().partition(installed);
                if side == Side::Runner {
                    installed.retain(|id| {
                        let card = self.state.find_installed(*id).map(|card| card.card);
                        !card.is_some_and(|card| self.state.resists_trashing(card))
                    });
                }
                let is_own = |state: &State, id: ObjectId| {
                    let found = state.locate(id);
                    found.is_some_and(|found| found.card.def.side == side)
                };
                let looked_at: Vec<_> = self.state.looked_at(side).map(|card| card.id).collect();
                let (from_deck, in_hand): (Vec<_>, Vec<_>) =
                    elsewhere.iter().partition(|id| looked_at.contains(id));
                for id in installed {
                    let is_own = is_own(&self.state, id);
                    let robbed = side == Side::Runner && self.state.whereabouts(id).is_some();
                    let card = self.state.find_installed(id);
                    let cost = card.map_or(0, |card| card.card.def.cost);
                    let rezzed = card
                        .filter(|card| card.is_faceup() && !self.state.is_blank(id))
                        .map(|card| card.card);
                    self.state.cost_of_trashed = cost;
                    if side == Side::Corp
                        && !is_own
                        && self.state.encountered() == Some(source)
                        && let Some(encounter) = &mut self.state.encounter
                    {
                        encounter.trashed = true;
                    }
                    if is_own {
                        self.state.trash_own(id, events);
                    } else {
                        self.state.trash_installed(id, events);
                    }
                    if robbed {
                        self.announce(Happening::RunnerTrashed {
                            accessing: false,
                            installed: true,
                            rezzed,
                        });
                    }
                }
                if !from_deck.is_empty() {
                    for id in from_deck {
                        self.state.trash_looked_at(side, id, events);
                    }
                    self.announce(match side {
                        Side::Corp => Happening::TrashedFromRd,
                        Side::Runner => Happening::RunnerTrashed {
                            accessing: false,
                            installed: false,
                            rezzed: None,
                        },
                    });
                }
                let (own, theirs): (Vec<_>, Vec<_>) =
                    in_hand.into_iter().partition(|id| is_own(&self.state, *id));
                if !theirs.is_empty() {
                    let owner = side.opponent();
                    self.state
                        .trash_from_hand(owner, side, &theirs, false, events);
                }
                if !own.is_empty() {
                    self.trash_from_hand(side, &own, false, events);
                }
            }
            Do::Remove => {
                for id in cards {
                    self.state.remove_from_game(*id, events);
                }
            }
            Do::Rez => {
                for id in cards {
                    self.rez(*id, events);
                }
            }
            Do::Derez => {
                for id in cards {
                    self.state.derez(*id, events);
                }
            }
            Do::DerezForCost => {
                for id in cards {
                    let cost = self.installed_mut(*id).card.def.cost;
                    self.state.gain_credits(side, cost, Some(source), events);
                    self.state.derez(*id, events);
                }
                self.announce(Happening::GainedCredits(source));
            }
            Do::Place(counter, amount) => {
                let amount = self.amount(amount, context);
                for id in cards {
                    self.state.place(*id, counter, amount, events);
                }
            }
            Do::AddToHand => {
                for id in cards {
                    self.state.give_back(*id, Pile::Hand, events);
                }
            }
            Do::ShuffleIntoDeck => {
                let first = self.state.locate(cards[0]);
                let owner = first.map_or(side, |found| found.card.def.side);
                for id in cards {
                    self.state.give_back(*id, Pile::Deck, events);
                }
                self.state.shuffle(owner, events);
            }
            Do::PutOnTop => {
                for id in cards {
                    self.state.put_on_top(*id, events);
                }
            }
            Do::Reveal => {
                let looked_at = |id| self.state.looked_at(side).find(|card| card.id == id);
                let shown = cards.iter().filter_map(|id| {
                    let held = self.state.in_hand_or_discard(*id);
                    held.or_else(|| looked_at(*id))
                });
                let shown = shown.collect();
                self.state.reveal(side, shown, events);
            }
            Do::RevealOthers => {
                let mut others = self.state.players[side].hand.clone();
                others.retain(|card| !cards.contains(&card.id));
                self.state.reveal(side, others, events);
            }
            Do::SwapWithApproached => {
                let approached = self.state.run.as_ref().and_then(|run| run.ice);
                if let Some(ice) = approached {
                    self.state.swap_in(ice, cards[0], events);
                }
            }
            Do::SwapInFor(which) => {
                let old = self.which(which, context);
                if let Some(old) = old.filter(|id| self.state.find_installed(*id).is_some()) {
                    self.leave_ice(old);
                    self.state.swap_in(old, cards[0], events);
                }
            }
            Do::PutOnBottom => {
                for id in cards {
                    self.state.put_on_bottom(*id, events);
                }
            }
            Do::Host => {
                for id in cards {
                    self.state.put_onto(*id, source.id, true, events);
                }
            }
            Do::Attach(which) => {
                if let Some(moved) = self.which(which, context) {
                    self.state.attach(moved, cards[0], events);
                }
            }
            Do::InstallInward => {
                let Some((server, position)) = self.state.ice_position(source.id) else {
                    return;
                };
                let at = Destination::Server(server);
                let installing = self.state.begin_install(side, cards[0], at, Price::Free);
                installing.position = Some(position);
                self.frames.push(Frame::Install);
            }
            Do::Swap => {
                if let [a, b] = cards {
                    self.state.swap_ice([*a, *b], events);
                }
            }
            Do::SwapWith(which) => {
                if let Some(other) = self.which(which, context) {
                    self.state.swap_ice([other, cards[0]], events);
                }
            }
            Do::KeepOnly => {
                let others: Vec<ObjectId> =
                    self.state.looked_at(side).map(|card| card.id).collect();
                for id in others.iter().filter(|id| !cards.contains(id)) {
                    self.state.remove_from_game(*id, events);
                }
            }
            Do::Arrange => self.state.arrange(side, cards, events),
            Do::MoveToAnotherRoot => {
                self.frames
                    .extend(cards.iter().map(|id| Frame::MoveToRoot(*id)));
            }
            Do::Blank => {
                // The Corp's next turn is the next one, or the one after that.
                let until = match self.state.active {
                    Side::Corp => self.state.turn + 2,
                    Side::Runner => self.state.turn + 1,
                };
                let blank = cards.iter().map(|id| (*id, until));
                self.state.blank.extend(blank);
            }
            Do::CannotBreak => {
                if let Some(run) = &mut self.state.run {
                    run.cannot_break.extend(cards);
                }
            }
            Do::Remember => {
                self.state.chosen_cards.retain(|(by, _)| *by != source.id);
                let chosen = cards.iter().map(|id| (source.id, *id));
                self.state.chosen_cards.extend(chosen);
                events.extend(cards.iter().map(|card| Event::CardChosen {
                    by: source.id,
                    card: *card,
                }));
            }
            Do::Access { spares_agendas } => {
                self.access_picked(cards[0], spares_agendas, events);
            }
            Do::Protect => {
                let hand = self.state.players[side].hand.iter();
                let shown: Vec<Card> = hand.filter(|c| cards.contains(&c.id)).copied().collect();
                self.state
                    .protected
                    .extend(shown.iter().map(|card| card.def.id));
                self.state.reveal(side, shown, events);
            }
        }
    }

    /// Shows a player their own deck if they are searching it. Nobody else sees
    /// it.
    fn look_through(&mut self, from: &[Zone], side: Side) {
        if searches(from) {
            self.state.looking = Some(Looking {
                by: side,
                deck: side,
                cards: self.state.players[side].deck.len(),
            });
        }
    }

    /// Asks for one more card to install, if the player wants to and can.
    pub(super) fn install_from_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        install: &'static Install,
        left: usize,
        events: &mut Vec<Event>,
    ) {
        if left == 0 {
            return;
        }
        let mut options = self.installs(install, context);
        self.look_through(&install.from, context.side);
        if options.is_empty() {
            self.stop_searching(install, context.side, events);
            return;
        }
        if install.optional {
            options.push(Choice::Pass);
        }
        self.frames.push(Frame::InstallFrom {
            context,
            effect,
            install,
            left,
        });
        let Context { side, source, .. } = context;
        self.ask_for(source, effect, side, DecisionKind::Install, options);
    }

    /// Shuffles the deck a player was searching for a card to install, if they
    /// were.
    pub(super) fn stop_searching(
        &mut self,
        install: &Install,
        side: Side,
        events: &mut Vec<Event>,
    ) {
        if searches(&install.from) {
            self.state.looking = None;
            self.state.shuffle(side, events);
        }
    }

    /// Lets the rest of an ability go on to use a card that it searched a deck
    /// for and is having installed.
    pub(super) fn note_found(&mut self, install: &Install, card: ObjectId) {
        if let [
            ..,
            Frame::Resolve { context: rest, .. },
            Frame::InstallFrom { context, .. },
        ] = &mut self.frames[..]
            && rest.source.id == context.source.id
            && searches(&install.from)
        {
            rest.it = Some(card);
        }
    }

    /// Asks the Corp for one more card from HQ, and for at least as many as
    /// R&D is short of. Then everything is trashed at once.
    pub(super) fn sabotage_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        cards: usize,
        chosen: Vec<ObjectId>,
        events: &mut Vec<Event>,
    ) {
        let corp = &self.state.players[Side::Corp];
        let hand = corp.hand.iter().map(|card| card.id);
        let left: Vec<ObjectId> = hand.filter(|id| !chosen.contains(id)).collect();
        let from_deck = cards - chosen.len();
        if from_deck == 0 || left.is_empty() {
            self.sabotage(&chosen, from_deck, events);
            return;
        }
        let stop = (from_deck <= corp.deck.len()).then_some(if chosen.is_empty() {
            Choice::Pass
        } else {
            Choice::Done
        });
        let options = left.into_iter().map(Choice::Target).chain(stop).collect();
        self.frames.push(Frame::Sabotage {
            context,
            effect,
            cards,
            chosen,
        });
        let kind = DecisionKind::Target;
        self.ask_for(context.source, effect, Side::Corp, kind, options);
    }

    /// Trashes cards the Corp picked from HQ, and the rest from R&D.
    pub(super) fn sabotage(
        &mut self,
        from_hq: &[ObjectId],
        from_rd: usize,
        events: &mut Vec<Event>,
    ) {
        self.state.sabotage(from_hq, from_rd, events);
        if from_rd > 0 {
            self.announce(Happening::TrashedFromRd);
        }
        if !from_hq.is_empty() {
            self.announce(Happening::TrashedFromHand(Side::Corp));
        }
    }

    /// Every way to install a card that this allows.
    pub(super) fn installs(&self, install: &Install, context: Context) -> Vec<Choice> {
        let mut cards = self.candidates(&install.from, &install.like, context);
        if install.from.contains(&Zone::Hand) {
            let lent = self.state.as_in_hand(context.side).into_iter();
            cards.extend(lent.filter(|card| install.like.fits(*card, None, self.state.turn)));
        }
        let only = install.only.map(|which| self.which(which, context));
        let source = context.source.id;
        // The server it cannot go in, if it has to go in another.
        let here = match install.to {
            Where::AnotherRemote => context.cause.and_then(|card| self.state.whereabouts(card)),
            _ => self.state.last_whereabouts(source),
        };
        let here = here.map(Destination::Server);
        cards
            .into_iter()
            .filter(|card| only.is_none_or(|only| only == Some(card.id)))
            .flat_map(|card| {
                let in_root = !card.def.is_ice();
                self.ways_to_install(card, self.state.settled(install.price, source))
                    .into_iter()
                    .filter_map(move |way| way_to(way, install.to, source, here, in_root))
            })
            .collect()
    }

    /// Finishes searching a deck. The rest of the ability can go on to use the
    /// card that was found.
    pub(super) fn found(
        &mut self,
        side: Side,
        id: Option<ObjectId>,
        to_top: bool,
        events: &mut Vec<Event>,
    ) {
        let found = self.state.finish_search(side, id, to_top, events);
        if let Some(Frame::Resolve { context, .. }) = self.frames.last_mut() {
            context.it = found.map(|card| card.id);
        }
    }

    /// Every card a player could have that is worth naming, by title. An agenda
    /// is only in decks of its own faction, unless either is neutral.
    pub(super) fn nameable(&self, whose: Side, like: &Filter) -> Vec<Choice> {
        let identity = self.state.players[whose].identity;
        let possible = |def: &&'static CardDef| {
            let is_agenda = def.is_agenda();
            let own = def.faction == identity.def.faction || def.faction.is_neutral();
            let own = own || identity.def.faction.is_neutral();
            let card = Card { def, ..identity };
            def.side == whose
                && !matches!(def.card_type, CardType::Identity { .. })
                && (own || !is_agenda)
                && like.fits(card, None, self.state.turn)
        };
        let mut names: Vec<_> = cards::all().iter().filter(possible).collect();
        names.sort_by_key(|def| &def.title);
        names
            .into_iter()
            .map(|def| Choice::Name(def.name()))
            .collect()
    }
}

/// Whose cards are in this place, for a player who picks from it.
fn owner_of(zone: &Zone, picker: Side) -> Side {
    match zone {
        Zone::Grip | Zone::Heap => Side::Runner,
        Zone::Installed(whose) => *whose,
        _ => picker,
    }
}

/// Whether any of these places is a deck that has to be searched.
pub(super) fn searches(from: &[Zone]) -> bool {
    let deck = |zone: &Zone| matches!(zone, Zone::Deck | Zone::DeckJustBelow);
    from.iter().any(deck)
}

/// This way to install a card if it goes where it may, for an ability of
/// `source` in the server `here`. Only ice goes anywhere but in the root.
fn way_to(
    way: Choice,
    to: Where,
    source: ObjectId,
    here: Option<Destination>,
    in_root: bool,
) -> Option<Choice> {
    let (Choice::Install { at, .. } | Choice::InstallFaceup { at, .. }) = way else {
        return None;
    };
    let suits = match to {
        Where::Anywhere => true,
        Where::Remote => match at {
            Destination::Server(server) => server.is_remote(),
            Destination::NewRemote => true,
            _ => false,
        },
        Where::Central => matches!(at, Destination::Server(server) if !server.is_remote()),
        Where::NewRemote => at == Destination::NewRemote,
        Where::AnotherServer => Some(at) != here,
        Where::NotInThisRoot => !in_root || Some(at) != here,
        Where::AnotherRemote => {
            let remote = match at {
                Destination::Server(server) => server.is_remote(),
                at => at == Destination::NewRemote,
            };
            remote && Some(at) != here
        }
        // A trojan goes on ice as ever, and anything else on the card itself.
        Where::OnThis => match (way, at) {
            (Choice::Install { card, .. }, Destination::Rig) => {
                let at = Destination::On(source);
                return Some(Choice::Install { card, at });
            }
            (_, Destination::On(host)) => host != source,
            _ => false,
        },
    };
    suits.then_some(way)
}
