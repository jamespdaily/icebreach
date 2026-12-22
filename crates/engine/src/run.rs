use serde::{Deserialize, Serialize};

use crate::state::{DiscardedCard, State, WinReason, new_object, take};
use crate::{
    Card, CardDef, CardType, Constant, Cost, Effect, Event, ObjectId, SeenCard, ServerId, Side,
};

/// A run that a card starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunPlan {
    /// Which servers can be run.
    pub servers: Servers,
    /// How much more it costs to rez ice during the run.
    pub rez_cost_increase: u32,
    /// What happens if the run is successful.
    pub if_successful: &'static [Effect],
}

/// The servers a card can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Servers {
    /// Any server.
    Any,
    /// HQ or R&D.
    HqOrRd,
    /// A central server the Runner has not run this turn.
    CentralNotRunThisTurn,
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
    pub rez_cost_increase: u32,
    /// The card that started the run, and what it does if successful.
    pub if_successful: Option<(Card, &'static [Effect])>,
    pub successful: bool,
    pub extra_access: usize,
    pub trash_after: Vec<Card>,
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
    pub accessing: Option<Accessed>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Accessed {
    pub card: Card,
    pub from: AccessedFrom,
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
        if viewer == Side::Corp && self.from == AccessedFrom::Deck {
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

    pub fn servers_to_run(&self, servers: Servers) -> Vec<ServerId> {
        self.servers
            .iter()
            .map(|server| server.id)
            .filter(|id| match servers {
                Servers::Any => true,
                Servers::HqOrRd => matches!(id, ServerId::Hq | ServerId::Rd),
                Servers::CentralNotRunThisTurn => {
                    !id.is_remote() && !self.run_this_turn.contains(id)
                }
            })
            .collect()
    }

    pub fn begin_run(
        &mut self,
        server: ServerId,
        plan: Option<(Card, RunPlan)>,
        events: &mut Vec<Event>,
    ) {
        self.run_this_turn.push(server);
        self.run = Some(Run {
            server,
            inward: self.server(server).ice.len(),
            ice: None,
            encounter: None,
            rez_cost_increase: plan.map_or(0, |(_, plan)| plan.rez_cost_increase),
            if_successful: plan.map(|(card, plan)| (card, plan.if_successful)),
            successful: false,
            extra_access: 0,
            trash_after: Vec::new(),
            breach: None,
        });
        events.push(Event::RunBegan { server });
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
        for card in &mut self.rig {
            card.boost = 0;
        }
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
        events.push(Event::SubroutineResolved { card: ice, index });
        Some((ice, ice.def.subroutines().nth(index)?))
    }

    /// Strength with everything that changes it, for ice and icebreakers.
    pub fn strength(&self, id: ObjectId) -> Option<u32> {
        let installed = self.find_installed(id)?;
        let on_remote = self
            .servers
            .iter()
            .any(|server| server.is_remote() && server.ice.iter().any(|ice| ice.card.id == id));
        let bonus = |constant| match constant {
            Constant::StrengthOnRemote(amount) if on_remote && installed.is_faceup() => amount,
            _ => 0,
        };
        let bonuses: u32 = installed.card.def.constants().map(bonus).sum();
        Some(installed.card.def.strength()? + bonuses + installed.boost)
    }

    pub fn rez_cost(&self, def: &CardDef) -> u32 {
        let increase = match &self.run {
            Some(run) if def.is_ice() => run.rez_cost_increase,
            _ => 0,
        };
        def.cost + increase
    }

    /// Credits on a card being played that the Runner may spend in this run.
    pub fn credits_for_this_run(&self) -> u32 {
        if self.run.is_none() {
            return 0;
        }
        self.play_area.iter().map(|played| played.credits).sum()
    }

    pub fn runner_can_pay(&self, cost: Cost) -> bool {
        let runner = &self.players[Side::Runner];
        match cost {
            Cost::Credits(amount) => amount <= runner.credits + self.credits_for_this_run(),
            Cost::Clicks(amount) | Cost::LoseClicks(amount) => amount <= runner.clicks,
        }
    }

    /// Spends credits from the card being played.
    pub fn spend_run_credits(&mut self, amount: u32, events: &mut Vec<Event>) {
        if amount == 0 {
            return;
        }
        let played = self
            .play_area
            .iter_mut()
            .find(|played| played.credits >= amount)
            .expect("only affordable splits are offered");
        played.credits -= amount;
        events.push(Event::HostedCreditsSpent {
            card: played.card.id,
            amount,
        });
    }

    pub fn succeed(&mut self, events: &mut Vec<Event>) {
        self.successful_run_on = self.turn;
        let run = self.run_mut();
        run.successful = true;
        let server = run.server;
        events.push(Event::RunSucceeded { server });
    }

    pub fn begin_breach(&mut self, events: &mut Vec<Event>) {
        let run = self.run.as_ref().expect("a run is in progress");
        let server = run.server;
        let mut extra = run.extra_access;
        if server == ServerId::Hq {
            if self.hq_breached_on != self.turn {
                extra += self
                    .constants(Side::Runner)
                    .map(|constant| match constant {
                        Constant::FirstHqBreach(cards) => cards,
                        _ => 0,
                    })
                    .sum::<usize>();
            }
            self.hq_breached_on = self.turn;
        }
        self.run_mut().breach = Some(Breach {
            random_left: 1 + extra,
            accessed: Vec::new(),
            accessing: None,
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
                },
                |installed| Accessed {
                    card: installed.card,
                    from: AccessedFrom::Root,
                },
            ),
            Candidate::FromHand => {
                let cards: Vec<&Card> = corp.hand.iter().filter(new).collect();
                Accessed {
                    card: *cards[self.rng.index(cards.len())],
                    from: AccessedFrom::Hand,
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
            },
        };
        let breach = self.breach_mut();
        if matches!(candidate, Candidate::FromHand | Candidate::FromDeck) {
            breach.random_left -= 1;
        }
        breach.accessed.push(accessed);
        breach.accessing = Some(accessed);
        events.push(Event::Accessed {
            card: accessed.card.into(),
            server,
            from_deck: accessed.from == AccessedFrom::Deck,
        });
        accessed
    }

    fn breach_mut(&mut self) -> &mut Breach {
        let breach = self.run_mut().breach.as_mut();
        breach.expect("a server is being breached")
    }

    /// The card being accessed, if any.
    pub fn accessing(&self) -> Option<Accessed> {
        self.run.as_ref()?.breach.as_ref()?.accessing
    }

    pub fn end_access(&mut self) {
        self.breach_mut().accessing = None;
    }

    /// Takes the accessed card from wherever it is.
    fn remove_accessed(&mut self) -> &'static CardDef {
        let accessed = self.accessing().expect("a card is being accessed");
        self.end_access();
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
        let CardType::Agenda { points, .. } = def.card_type else {
            unreachable!("only agendas are stolen");
        };
        let card = new_object(&mut self.next_object, def);
        self.players[Side::Runner].score_area.push(card);
        events.push(Event::Stolen { card, points });
        card
    }

    pub fn lose_credits(&mut self, side: Side, amount: u32, events: &mut Vec<Event>) {
        let credits = &mut self.players[side].credits;
        let amount = amount.min(*credits);
        *credits -= amount;
        if amount > 0 {
            events.push(Event::CreditsLost { side, amount });
        }
    }

    /// Trashes cards at random from the grip, all at once. More damage than
    /// there are cards wins the game for the Corp [1.7.2b].
    pub fn net_damage(&mut self, amount: u32, events: &mut Vec<Event>) {
        self.damaged.clear();
        for _ in 0..amount {
            let grip = &mut self.players[Side::Runner].hand;
            if grip.is_empty() {
                break;
            }
            let trashed = grip.remove(self.rng.index(grip.len()));
            let card = new_object(&mut self.next_object, trashed.def);
            self.players[Side::Runner]
                .discard
                .push(DiscardedCard { card, faceup: true });
            self.damaged.push(card);
        }
        let cards = self.damaged.clone();
        let flatlined = cards.len() < usize::try_from(amount).expect("damage is small");
        events.push(Event::NetDamage { amount, cards });
        if flatlined {
            self.end(Side::Corp, WinReason::Flatlined, events);
        }
    }

    /// Finishes the run and returns the cards to trash now that it is over.
    pub fn end_run(&mut self, events: &mut Vec<Event>) -> Vec<Card> {
        self.end_encounter();
        let run = self.run.take().expect("a run is in progress");
        events.push(Event::RunEnded {
            server: run.server,
            successful: run.successful,
        });
        run.trash_after
    }
}
