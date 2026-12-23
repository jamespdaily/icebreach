use serde::{Deserialize, Serialize};

use crate::ability::{Change, Constant, Duration};
use crate::server::Counters;
use crate::state::{DiscardedCard, State, new_object, take};
use crate::{Ability, Card, CardDef, Effect, Event, ObjectId, SeenCard, ServerId, Side};

/// A run that a card starts.
#[derive(Debug, PartialEq, Eq)]
pub struct RunPlan {
    /// Which servers can be run.
    pub servers: Servers,
    /// What is different during the run.
    pub during: Vec<Change>,
    /// The server the Runner approaches instead, once past the ice.
    pub instead: Option<ServerId>,
    /// What happens if the run is successful.
    pub if_successful: Vec<Effect>,
    /// Whether the first time the Corp would end the run it does not, unless
    /// the Corp trashes a random card from HQ for each card in the root of the
    /// server.
    pub holds_out: bool,
}

/// What came of a run, which abilities may ask about once it is over.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LastRun {
    /// How many times the Runner accessed a card.
    pub accessed: u32,
    /// Whether they stole an agenda.
    pub stole: bool,
}

/// Some of the servers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Servers {
    /// Any server.
    Any,
    /// R&D only.
    Rd,
    /// HQ only.
    Hq,
    /// Archives only.
    Archives,
    /// HQ or R&D.
    HqOrRd,
    /// Any central server.
    Central,
    /// A central server the Runner has not run this turn.
    CentralNotRunThisTurn,
}

impl Servers {
    /// Whether this server is one of them, whatever has happened this turn.
    #[must_use]
    pub const fn include(self, server: ServerId) -> bool {
        match self {
            Self::Any => true,
            Self::Rd => matches!(server, ServerId::Rd),
            Self::Hq => matches!(server, ServerId::Hq),
            Self::Archives => matches!(server, ServerId::Archives),
            Self::HqOrRd => matches!(server, ServerId::Hq | ServerId::Rd),
            Self::Central | Self::CentralNotRunThisTurn => !server.is_remote(),
        }
    }
}

/// Something the Runner can access next [7.3.3].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Candidate {
    /// This card, in the root of the server or in Archives.
    Card(ObjectId),
    /// A random card from HQ.
    FromHand,
    /// The next card down in R&D.
    FromDeck,
}

/// The run in progress.
#[derive(Clone, Debug)]
pub(crate) struct Run {
    pub server: ServerId,
    /// How many pieces of ice are inward of the Runner's position. The
    /// position itself lasts even if its ice is gone [6.2.4].
    pub inward: usize,
    /// The ice at the Runner's position, if they have one and it is there.
    pub ice: Option<ObjectId>,
    pub encounter: Option<Encounter>,
    /// The server to approach instead of this one.
    pub instead: Option<ServerId>,
    /// The servers that the card that started the run lets the Runner run.
    pub meant_for: Servers,
    /// The card that started the run, and what it does if successful.
    pub if_successful: Option<(Card, &'static [Effect])>,
    pub successful: bool,
    /// Whether any subroutine has resolved.
    pub subroutine_resolved: bool,
    /// The card that will keep the run going once, if one still will.
    pub holds_out: Option<Card>,
    pub extra_access: usize,
    /// What cards said to do when the run ends.
    pub after: Vec<(Card, &'static [Effect])>,
    pub breach: Option<Breach>,
}

#[derive(Clone, Debug)]
pub(crate) struct Encounter {
    /// Whether each subroutine has been broken.
    pub broken: Vec<bool>,
    /// The first subroutine that has not had its turn to resolve.
    pub next: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Breach {
    /// How many cards may still be chosen from HQ or R&D [7.3.5].
    pub random_left: usize,
    /// Everything accessed so far. The Runner can still see these cards
    /// [7.3.1a], and cannot choose them again [7.4.3].
    pub accessed: Vec<Accessed>,
    /// The cards that were in the root when the breach began. The Runner need
    /// not access any that join them [7.4.6a].
    pub at_first: Vec<ObjectId>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Accessed {
    pub card: Card,
    pub from: AccessedFrom,
    /// The server it was in when the Runner accessed it.
    pub server: ServerId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AccessedFrom {
    Root,
    Hand,
    Deck,
    Discard,
}

impl Accessed {
    /// The card as `viewer` sees it. The Corp does not see what is accessed
    /// from R&D [7.1.2].
    pub fn seen_by(self, viewer: Side) -> SeenCard {
        let seen = SeenCard::from(self.card);
        let mut constants = self.card.def.constants();
        let revealed = constants.any(|constant| *constant == Constant::RevealedInRd);
        if viewer == Side::Corp && self.from == AccessedFrom::Deck && !revealed {
            seen.hidden()
        } else {
            seen
        }
    }
}

impl Breach {
    pub fn has_accessed(&self, id: ObjectId) -> bool {
        self.accessed.iter().any(|accessed| accessed.card.id == id)
    }
}

impl State {
    pub fn run_mut(&mut self) -> &mut Run {
        self.run.as_mut().expect("a run is in progress")
    }

    pub fn begin_run(
        &mut self,
        server: ServerId,
        plan: Option<(Card, &'static RunPlan)>,
        events: &mut Vec<Event>,
    ) {
        self.last_run = LastRun::default();
        self.accessed_in_archives.clear();
        self.run = Some(Run {
            server,
            inward: self.server(server).ice.len(),
            ice: None,
            encounter: None,
            instead: plan.and_then(|(_, plan)| plan.instead),
            meant_for: plan.map_or(Servers::Any, |(_, plan)| plan.servers),
            if_successful: plan.map(|(card, plan)| (card, plan.if_successful.as_slice())),
            successful: false,
            subroutine_resolved: false,
            holds_out: plan.and_then(|(card, plan)| plan.holds_out.then_some(card)),
            extra_access: 0,
            after: Vec::new(),
            breach: None,
        });
        if let Some((card, plan)) = plan {
            for change in &plan.during {
                self.change(Duration::Run, change, card.id);
            }
        }
        events.push(Event::RunBegan { server });
    }

    /// Whether the server being run no longer exists.
    pub fn is_run_nowhere(&self) -> bool {
        let gone = |run: &Run| self.servers.iter().all(|server| server.id != run.server);
        self.run.as_ref().is_some_and(gone)
    }

    /// Whether moving the Runner there would do anything. They have to be on
    /// their way to a server still, and not approaching that very position
    /// [6.2.8c, 6.2.8d].
    pub fn can_move_runner(&self, server: ServerId) -> bool {
        let there = |run: &Run| {
            let outermost = self.server(server).ice.last().map(|ice| ice.card.id);
            run.server == server
                && run.encounter.is_none()
                && run.ice.is_some()
                && run.ice == outermost
        };
        let run = self.run.as_ref();
        run.is_some_and(|run| !run.successful && !there(run))
    }

    /// Moves the Runner to the outermost position of a server, which becomes the
    /// attacked server. Returns whether there is ice there [6.2.8b].
    pub fn move_runner(&mut self, server: ServerId, events: &mut Vec<Event>) -> bool {
        self.end_encounter();
        let ice = self.server(server).ice.len();
        let run = self.run_mut();
        run.server = server;
        run.inward = ice;
        run.ice = None;
        run.instead = None;
        // What the card that started the run promised was about its own
        // servers [6.7.4a].
        if !run.meant_for.include(server) {
            run.if_successful = None;
        }
        events.push(Event::RunMoved { server });
        self.move_inward()
    }

    /// Moves the Runner one position inward. Returns whether there was one.
    pub fn move_inward(&mut self) -> bool {
        let run = self.run.as_mut().expect("a run is in progress");
        let Some(position) = run.inward.checked_sub(1) else {
            run.ice = None;
            return false;
        };
        run.inward = position;
        let server = run.server;
        let ice = self.server(server).ice[position].card.id;
        self.run_mut().ice = Some(ice);
        true
    }

    /// The ice being encountered and what it is.
    pub fn encountered(&self) -> Option<Card> {
        let run = self.run.as_ref()?;
        run.encounter.as_ref()?;
        Some(self.find_installed(run.ice?)?.card)
    }

    pub fn begin_encounter(&mut self, ice: Card, events: &mut Vec<Event>) {
        self.run_mut().encounter = Some(Encounter {
            broken: vec![false; ice.def.subroutines().count()],
            next: 0,
        });
        events.push(Event::IceEncountered { card: ice });
    }

    pub fn end_encounter(&mut self) {
        self.run_mut().encounter = None;
        self.expire(Duration::Encounter);
    }

    pub fn unbroken(&self) -> Vec<usize> {
        let encounter = self.run.as_ref().and_then(|run| run.encounter.as_ref());
        encounter.map_or_else(Vec::new, |encounter| {
            (0..encounter.broken.len())
                .filter(|index| !encounter.broken[*index])
                .collect()
        })
    }

    pub fn break_subroutine(&mut self, index: usize, events: &mut Vec<Event>) {
        let card = self.encountered().expect("ice is being encountered").id;
        let encounter = self.run_mut().encounter.as_mut();
        encounter.expect("ice is being encountered").broken[index] = true;
        events.push(Event::SubroutineBroken { card, index });
    }

    /// The next unbroken subroutine to resolve, which then has had its turn.
    pub fn next_subroutine(
        &mut self,
        events: &mut Vec<Event>,
    ) -> Option<(Card, &'static [Effect])> {
        let ice = self.encountered()?;
        let encounter = self.run_mut().encounter.as_mut()?;
        let index =
            (encounter.next..encounter.broken.len()).find(|index| !encounter.broken[*index])?;
        encounter.next = index + 1;
        self.run_mut().subroutine_resolved = true;
        events.push(Event::SubroutineResolved { card: ice, index });
        Some((ice, ice.def.subroutines().nth(index)?))
    }

    pub fn succeed(&mut self, events: &mut Vec<Event>) {
        let run = self.run_mut();
        run.successful = true;
        let server = run.server;
        events.push(Event::RunSucceeded { server });
    }

    pub fn begin_breach(&mut self, events: &mut Vec<Event>) {
        let run = self.run.as_ref().expect("a run is in progress");
        let server = run.server;
        let extra = run.extra_access;
        let root = self.server(server).root.iter();
        let at_first = root.map(|installed| installed.card.id).collect();
        self.run_mut().breach = Some(Breach {
            random_left: 1 + extra,
            accessed: Vec::new(),
            at_first,
        });
        events.push(Event::Breached { server });
        if server == ServerId::Archives {
            let turned: Vec<Card> = self.players[Side::Corp]
                .discard
                .iter_mut()
                .filter(|discarded| !discarded.faceup)
                .map(|discarded| {
                    discarded.faceup = true;
                    discarded.card
                })
                .collect();
            if !turned.is_empty() {
                events.push(Event::ArchivesTurnedUp { cards: turned });
            }
        }
    }

    /// Lets the Runner access more cards from HQ or R&D, in this breach or the
    /// one to come.
    pub fn access_more(&mut self, cards: usize) {
        let run = self.run_mut();
        match &mut run.breach {
            Some(breach) => breach.random_left += cards,
            None => run.extra_access += cards,
        }
    }

    /// What the Runner can access next [7.4].
    pub fn candidates(&self) -> Vec<Candidate> {
        let Some(run) = &self.run else {
            return Vec::new();
        };
        let Some(breach) = &run.breach else {
            return Vec::new();
        };
        let new = |card: &Card| !breach.has_accessed(card.id);
        let corp = &self.players[Side::Corp];
        // A remote is gone once its last card leaves.
        let root = self.servers.iter().filter(|server| server.id == run.server);
        let mut candidates: Vec<Candidate> = root
            .flat_map(|server| &server.root)
            .map(|installed| installed.card)
            .filter(new)
            .map(|card| Candidate::Card(card.id))
            .collect();
        match run.server {
            ServerId::Hq if breach.random_left > 0 && corp.hand.iter().any(new) => {
                candidates.push(Candidate::FromHand);
            }
            ServerId::Rd if breach.random_left > 0 && corp.deck.iter().any(new) => {
                candidates.push(Candidate::FromDeck);
            }
            ServerId::Archives => candidates.extend(
                corp.discard
                    .iter()
                    .map(|discarded| discarded.card)
                    .filter(new)
                    .map(|card| Candidate::Card(card.id)),
            ),
            _ => {}
        }
        candidates
    }

    /// Whether the Runner may leave this without accessing it, because it was
    /// installed in the root during the breach.
    pub fn is_newcomer(&self, candidate: Candidate) -> bool {
        let breach = self.run.as_ref().and_then(|run| run.breach.as_ref());
        match (candidate, breach) {
            (Candidate::Card(id), Some(breach)) => {
                self.find_installed(id).is_some() && !breach.at_first.contains(&id)
            }
            _ => false,
        }
    }

    pub fn access(&mut self, candidate: Candidate, events: &mut Vec<Event>) -> Accessed {
        let run = self.run.as_ref().expect("a run is in progress");
        let server = run.server;
        let breach = run.breach.as_ref().expect("a server is being breached");
        let new = |card: &&Card| !breach.has_accessed(card.id);
        let corp = &self.players[Side::Corp];
        let accessed = match candidate {
            Candidate::Card(id) => self.find_installed(id).map_or_else(
                || Accessed {
                    card: corp
                        .discard
                        .iter()
                        .map(|discarded| discarded.card)
                        .find(|card| card.id == id)
                        .expect("only candidates are offered"),
                    from: AccessedFrom::Discard,
                    server,
                },
                |installed| Accessed {
                    card: installed.card,
                    from: AccessedFrom::Root,
                    server,
                },
            ),
            Candidate::FromHand => {
                let cards: Vec<&Card> = corp.hand.iter().filter(new).collect();
                Accessed {
                    card: *cards[self.rng.index(cards.len())],
                    from: AccessedFrom::Hand,
                    server,
                }
            }
            Candidate::FromDeck => Accessed {
                card: *corp
                    .deck
                    .iter()
                    .rev()
                    .find(new)
                    .expect("only candidates are offered"),
                from: AccessedFrom::Deck,
                server,
            },
        };
        self.last_run.accessed += 1;
        if accessed.from == AccessedFrom::Discard {
            self.accessed_in_archives.push(accessed.card.def.id);
        }
        let breach = self.breach_mut();
        if matches!(candidate, Candidate::FromHand | Candidate::FromDeck) {
            breach.random_left -= 1;
        }
        breach.accessed.push(accessed);
        self.accessing = Some(accessed);
        events.push(Event::Accessed {
            card: accessed.card.into(),
            server,
            from_deck: accessed.from == AccessedFrom::Deck
                && accessed.seen_by(Side::Corp).known.is_none(),
        });
        accessed
    }

    /// Accesses a random card in HQ outside of a run, if there is one.
    pub fn access_hq(&mut self, events: &mut Vec<Event>) {
        let hand = &self.players[Side::Corp].hand;
        if hand.is_empty() {
            return;
        }
        let accessed = Accessed {
            card: hand[self.rng.index(hand.len())],
            from: AccessedFrom::Hand,
            server: ServerId::Hq,
        };
        self.accessing = Some(accessed);
        events.push(Event::Accessed {
            card: accessed.card.into(),
            server: ServerId::Hq,
            from_deck: false,
        });
    }

    fn breach_mut(&mut self) -> &mut Breach {
        let breach = self.run_mut().breach.as_mut();
        breach.expect("a server is being breached")
    }

    /// Takes the accessed card from wherever it is.
    fn remove_accessed(&mut self) -> &'static CardDef {
        let accessed = self.accessing.take().expect("a card is being accessed");
        let id = accessed.card.id;
        let corp = &mut self.players[Side::Corp];
        match accessed.from {
            AccessedFrom::Root => self.uninstall(id).card.def,
            AccessedFrom::Hand => take(&mut corp.hand, id).def,
            AccessedFrom::Deck => take(&mut corp.deck, id).def,
            AccessedFrom::Discard => {
                let index = corp.discard.iter().position(|d| d.card.id == id);
                corp.discard
                    .remove(index.expect("accessed cards stay put until taken"))
                    .card
                    .def
            }
        }
    }

    /// The Runner can see the card, so it goes to Archives face up [4.4.6b].
    pub fn trash_accessed(&mut self, events: &mut Vec<Event>) {
        let accessed = self.accessing.expect("a card is being accessed").card;
        let active = self.find_installed(accessed.id);
        let persists = active.is_some_and(|installed| installed.is_faceup())
            && accessed.def.abilities.iter().any(Ability::is_persistent);
        if let (true, Some(server)) = (persists, self.whereabouts(accessed.id)) {
            self.outlasting.push((accessed, server));
        }
        let def = self.remove_accessed();
        let card = new_object(&mut self.next_object, def);
        self.players[Side::Corp]
            .discard
            .push(DiscardedCard { card, faceup: true });
        events.push(Event::Trashed {
            side: Side::Corp,
            card: card.into(),
            faceup: true,
        });
    }

    pub fn steal(&mut self, events: &mut Vec<Event>) -> Card {
        let def = self.remove_accessed();
        self.last_run.stole = true;
        let card = new_object(&mut self.next_object, def);
        self.players[Side::Runner].score_area.push(card);
        self.on_others.push((card.id, Counters::default()));
        events.push(Event::Stolen {
            card,
            points: def.points(),
        });
        card
    }

    pub fn lose_credits(&mut self, side: Side, amount: u32, events: &mut Vec<Event>) {
        let credits = &mut self.players[side].credits;
        let amount = amount.min(*credits);
        *credits -= amount;
        self.just_lost = amount;
        if amount > 0 {
            events.push(Event::CreditsLost { side, amount });
        }
    }

    /// Finishes the run and returns it.
    pub fn end_run(&mut self, events: &mut Vec<Event>) -> Run {
        self.end_encounter();
        self.accessing = None;
        self.expire(Duration::Run);
        let run = self.run.take().expect("a run is in progress");
        events.push(Event::RunEnded {
            server: run.server,
            successful: run.successful,
        });
        run
    }
}
