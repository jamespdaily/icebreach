use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::ability::{Change, Constant, Cost, Counter, Duration, Forbidden, RigType};
use crate::happening::Happening;
use crate::server::{Counters, Installed, Kinds};
use crate::state::{State, new_object};
use crate::{Ability, Card, CardDef, Effect, Event, ObjectId, SeenCard, ServerId, Side, Subtype};

/// A run that a card starts.
#[derive(Debug, PartialEq, Eq)]
pub struct RunPlan {
    /// Which servers can be run.
    pub servers: Servers,
    /// Whether the Runner may choose not to.
    pub optional: bool,
    /// What is different during the run.
    pub during: Vec<Change>,
    /// What happens when the run begins.
    pub at_first: Vec<Effect>,
    /// What happens the first time the Runner encounters ice, the second, and
    /// so on.
    pub on_ice: Vec<Vec<Effect>>,
    /// Where the Runner goes instead, once past the ice.
    pub detour: Option<Detour>,
    /// What happens if the run is successful.
    pub if_successful: Vec<Effect>,
    /// Whether that also goes for servers other than these, if the Runner is
    /// moved to one. A card that says "when that run is successful" means any.
    pub wherever: bool,
    /// What happens when the run ends, successful or not.
    pub afterwards: Vec<Effect>,
    /// Whether the first time the Corp would end the run it does not, unless
    /// the Corp trashes a random card from HQ for each card in the root of the
    /// server.
    pub holds_out: bool,
    /// Whether cards in the root of the attacked server have no abilities
    /// during the run.
    pub blanks_root: bool,
    /// Whether the Runner ignores what the run costs besides the click.
    pub free: bool,
    /// What happens whenever the Runner encounters the ice they encountered
    /// last during the run before.
    pub on_last_ice: Vec<Effect>,
}

/// A change of server at the last moment.
#[derive(Debug, PartialEq, Eq)]
pub struct Detour {
    /// The servers it can lead to.
    pub to: Servers,
    /// What the Runner may pay to make it. Without a cost they have to.
    pub cost: Option<Cost>,
}

/// Something a card said would happen later.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Promise {
    pub source: Card,
    /// The card it is about, if it is about another.
    pub it: Option<ObjectId>,
    /// The server it is about, if it is about one.
    pub server: Option<ServerId>,
    pub effects: &'static [Effect],
}

/// What came of a run, which abilities may ask about once it is over.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LastRun {
    /// The ice they encountered last.
    pub last_ice: Option<ObjectId>,
    /// The server that was last attacked.
    pub server: Option<ServerId>,
    /// Whether the run was unsuccessful [6.8.4].
    pub unsuccessful: bool,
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
    /// Any remote server.
    Remote,
    /// Any server with ice protecting it.
    ProtectedByIce,
    /// The Runner's mark, if they have one.
    Mark,
    /// The server that was last run on.
    LastRun,
}

impl Servers {
    /// Whether this server is one of them, whatever has happened this turn.
    #[must_use]
    pub const fn include(self, server: ServerId) -> bool {
        match self {
            Self::Any | Self::ProtectedByIce | Self::LastRun => true,
            Self::Remote => server.is_remote(),
            Self::Rd => matches!(server, ServerId::Rd),
            Self::Hq => matches!(server, ServerId::Hq),
            Self::Archives => matches!(server, ServerId::Archives),
            Self::HqOrRd => matches!(server, ServerId::Hq | ServerId::Rd),
            Self::Central | Self::CentralNotRunThisTurn | Self::Mark => !server.is_remote(),
        }
    }
}

/// What it costs to run a server, on top of the click for the action [6.3.2b].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunCost {
    /// Credits to pay.
    pub credits: u32,
    /// Clicks to spend.
    pub clicks: u32,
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
    /// Where a card takes the Runner once past the ice, or lets them go.
    pub detour: Option<(Card, &'static Detour)>,
    /// What is left of the credits the Runner got for the Corp's bad
    /// publicity [10.6.3].
    pub fund: u32,
    /// The card that started the run, if one did.
    pub by: Option<ObjectId>,
    /// The servers that the card that started the run lets the Runner run.
    pub meant_for: Servers,
    /// The card that started the run, and what it does if successful.
    pub if_successful: Option<(Card, &'static [Effect])>,
    /// Whether the Runner has reached the server, so that the run cannot be
    /// unsuccessful any more [6.8.4a].
    pub reached: bool,
    pub successful: bool,
    /// The card that will keep the run going once, if one still will.
    pub holds_out: Option<Card>,
    /// Whether cards in the root of the attacked server have no abilities.
    pub blanks_root: bool,
    /// How many more cards the Runner accesses when they breach a server, for
    /// each card that said so.
    pub extra_access: Vec<(ServerId, usize)>,
    /// Whether something happens instead of the breach.
    pub skips_breach: bool,
    /// The server to breach, if it is not the one being run on.
    pub breaches: Option<ServerId>,
    /// The only cards the Runner can access, if a card says so.
    pub access_only: Option<ObjectId>,
    /// Cards the Runner cannot access.
    pub access_not: Vec<ObjectId>,
    /// What a card does the next times the Runner encounters ice.
    pub on_ice: Option<(Card, &'static [Vec<Effect>])>,
    /// What a card does whenever the Runner encounters a certain piece of ice.
    pub on_known_ice: Option<(ObjectId, Card, &'static [Effect])>,
    /// Subroutines that ice has gained for the run.
    pub gained: Vec<(ObjectId, &'static [Effect])>,
    /// Ice of which the Runner cannot break more than one printed subroutine in
    /// each encounter.
    pub limited: Vec<ObjectId>,
    /// Cards that cannot break subroutines.
    pub cannot_break: Vec<ObjectId>,
    /// What cards said to do when the run ends.
    pub after: Vec<Promise>,
}

#[derive(Clone, Debug)]
pub(crate) struct Encounter {
    pub ice: ObjectId,
    /// The ice's subroutines, with any it gained for the encounter.
    pub subroutines: Vec<&'static [Effect]>,
    /// Whether each subroutine has been broken.
    pub broken: Vec<bool>,
    /// The first subroutine that has not had its turn to resolve.
    pub next: usize,
    /// Where the printed subroutines are among them.
    pub printed: Range<usize>,
    /// Which card broke each subroutine, in the order they were broken.
    pub breaks: Vec<(usize, Card)>,
    /// Whether the ice has trashed an installed card of the Runner's.
    pub trashed: bool,
    /// The card whose subroutine resolves instead of each of these, if any.
    pub softened_by: Option<Card>,
    /// Kinds of ice it is until this is over, beyond what it is anyway.
    pub became: Kinds,
    /// The type of card the Corp named for it.
    pub named: Option<RigType>,
}

#[derive(Clone, Debug)]
pub(crate) struct Breach {
    pub server: ServerId,
    /// The Runner's cards that a card has been put on instead of accessing it.
    pub has_hosted: Vec<ObjectId>,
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
    /// Whether the Runner cannot steal or trash it if it is an agenda.
    pub spares_agendas: bool,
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

impl Run {
    /// The server the Runner breaches if nothing else happens.
    pub fn to_breach(&self) -> ServerId {
        let planned = || {
            let (_, effects) = self.if_successful?;
            effects.iter().find_map(|effect| match effect {
                Effect::BreachInstead(server) => Some(*server),
                _ => None,
            })
        };
        self.breaches.or_else(planned).unwrap_or(self.server)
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
        plan: Option<(Card, Option<ObjectId>, &'static RunPlan)>,
        events: &mut Vec<Event>,
    ) {
        let last_ice = self.last_run.last_ice;
        self.last_run = LastRun {
            server: Some(server),
            ..LastRun::default()
        };
        self.accessed_in_archives.clear();
        self.run = Some(Run {
            server,
            inward: self.server(server).ice.len(),
            ice: None,
            detour: plan.and_then(|(card, _, plan)| Some((card, plan.detour.as_ref()?))),
            fund: self.bad_publicity,
            skips_breach: false,
            breaches: None,
            access_only: None,
            access_not: Vec::new(),
            on_ice: plan.map(|(card, _, plan)| (card, plan.on_ice.as_slice())),
            by: plan.map(|(card, ..)| card.id),
            on_known_ice: plan.and_then(|(card, _, plan)| {
                let does_nothing = plan.on_last_ice.is_empty();
                Some((
                    last_ice.filter(|_| !does_nothing)?,
                    card,
                    plan.on_last_ice.as_slice(),
                ))
            }),
            gained: Vec::new(),
            limited: Vec::new(),
            cannot_break: Vec::new(),
            meant_for: plan
                .filter(|(_, _, plan)| !plan.wherever)
                .map_or(Servers::Any, |(_, _, plan)| plan.servers),
            if_successful: plan.map(|(card, _, plan)| (card, plan.if_successful.as_slice())),
            reached: false,
            successful: false,
            holds_out: plan.and_then(|(card, _, plan)| plan.holds_out.then_some(card)),
            blanks_root: plan.is_some_and(|(_, _, plan)| plan.blanks_root),
            extra_access: Vec::new(),
            after: plan
                .filter(|(_, _, plan)| !plan.afterwards.is_empty())
                .map(|(source, it, plan)| Promise {
                    source,
                    it,
                    server: Some(server),
                    effects: &plan.afterwards,
                })
                .into_iter()
                .collect(),
        });
        self.used_this_run.clear();
        if let Some((card, _, plan)) = plan {
            for change in &plan.during {
                self.change(Duration::Run, change, card.id, None);
            }
        }
        events.push(Event::RunBegan {
            server,
            fund: self.bad_publicity,
        });
    }

    /// Makes another server the attacked one.
    pub fn redirect(&mut self, server: ServerId, events: &mut Vec<Event>) {
        self.last_run.server = Some(server);
        self.run_mut().server = server;
        events.push(Event::RunMoved { server });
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
                && self.encounter.is_none()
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
        run.inward = ice;
        run.ice = None;
        run.detour = None;
        // What the card that started the run promised was about its own
        // servers [6.7.4a].
        if !run.meant_for.include(server) {
            run.if_successful = None;
        }
        self.redirect(server, events);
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
        Some(self.find_installed(self.encounter.as_ref()?.ice)?.card)
    }

    pub fn begin_encounter(&mut self, ice: Card, events: &mut Vec<Event>) {
        let (subroutines, printed) = self.subroutines(ice);
        let softened_by = self.softener();
        if self.run.is_some() {
            self.last_run.last_ice = Some(ice.id);
        }
        self.encounter = Some(Encounter {
            ice: ice.id,
            broken: vec![false; subroutines.len()],
            subroutines,
            next: 0,
            printed,
            breaks: Vec::new(),
            trashed: false,
            softened_by,
            became: Kinds::default(),
            named: None,
        });
        self.used_this_encounter.clear();
        events.push(Event::IceEncountered { card: ice });
    }

    /// Every subroutine a piece of ice has now, and which of them are printed on
    /// it.
    pub fn subroutines(&self, ice: Card) -> (Vec<&'static [Effect]>, Range<usize>) {
        let own = |wanted: bool| {
            self.constants_of(ice)
                .filter_map(move |constant| match constant {
                    Constant::SubroutineForEach {
                        each,
                        first,
                        effects,
                    } if *first == wanted => Some((*each, effects.as_slice())),
                    _ => None,
                })
                .flat_map(|(each, effects)| (0..self.count(each, ice.id)).map(move |_| effects))
        };
        let mut subroutines: Vec<_> = own(true).collect();
        let before = subroutines.len();
        subroutines.extend(ice.def.subroutines());
        let printed = before..subroutines.len();
        subroutines.extend(own(false));
        subroutines.extend(
            self.constants_of(ice)
                .filter_map(|constant| match constant {
                    Constant::SubroutineWhile(condition, effects) => {
                        self.holds(condition, ice.id).then_some(effects.as_slice())
                    }
                    _ => None,
                }),
        );
        let blank = self.is_blank(ice.id);
        let gained = self.run.iter().flat_map(|run| &run.gained);
        let gained = gained.filter(|(id, _)| *id == ice.id && !blank);
        subroutines.extend(gained.map(|(_, effects)| *effects));
        (subroutines, printed)
    }

    /// Every subroutine a piece of ice has where it is. Only rezzed ice has
    /// gained any.
    pub fn subroutines_now(&self, ice: Card) -> Vec<&'static [Effect]> {
        let installed = self.find_installed(ice.id);
        if installed.is_some_and(Installed::is_faceup) {
            self.subroutines(ice).0
        } else {
            ice.def.subroutines().collect()
        }
    }

    /// The card that this encounter is the first for at the server chosen for
    /// it. Later encounters there are not.
    fn softener(&mut self) -> Option<Card> {
        let here = self.run.as_ref()?.server;
        let chosen = self.chosen_servers.iter().filter(|(_, at)| *at == here);
        let ids: Vec<ObjectId> = chosen.map(|(card, _)| *card).collect();
        let lingering: Vec<ObjectId> = self.lingering().map(|card| card.id).collect();
        self.chosen_servers
            .retain(|(card, at)| *at != here || lingering.contains(card));
        self.active_cards(Side::Runner)
            .find(|card| ids.contains(&card.id))
    }

    /// The subroutine that resolves instead of any of the encountered ice's.
    pub fn softened(&self) -> Option<&'static [Effect]> {
        let encounter = self.encounter.as_ref()?;
        let card = encounter.softened_by?;
        self.find_installed(card.id)?;
        self.constants_of(card).find_map(|constant| match constant {
            Constant::SoftensEncounters(effects) => Some(effects.as_slice()),
            _ => None,
        })
    }

    /// Notes that a subroutine is resolving during the run.
    pub fn note_subroutine(&mut self, events: &mut Vec<Event>) {
        if self.run.is_none() {
            return;
        }
        self.this_turn.history.push(Happening::SubroutineResolved);
        let tallies = |card: &Card| {
            let mut constants = card.def.constants();
            constants.any(|constant| *constant == Constant::TalliesSubroutines)
        };
        let played = self.play_area.iter().map(|played| played.card);
        let tallying: Vec<Card> = played.filter(tallies).collect();
        for card in tallying {
            self.place(card.id, Counter::Power, 1, events);
        }
    }

    /// Gives ice a subroutine after its others for the rest of the run.
    pub fn gain_for_run(
        &mut self,
        ice: ObjectId,
        effects: &'static [Effect],
        events: &mut Vec<Event>,
    ) {
        if self.is_blank(ice) {
            return;
        }
        let encountered = self.encountered().filter(|card| card.id == ice);
        let Some(run) = &mut self.run else {
            return;
        };
        run.gained.push((ice, effects));
        if let (Some(card), Some(encounter)) = (encountered, &mut self.encounter) {
            encounter.subroutines.push(effects);
            encounter.broken.push(false);
            events.push(Event::SubroutineGained {
                card,
                effects,
                last: true,
            });
        }
    }

    /// The ice whose subroutines are resolving, if any are.
    pub fn resolving(&self) -> Option<Card> {
        let encounter = self.encounter.as_ref()?;
        self.encountered().filter(|_| encounter.next > 0)
    }

    /// Gives the ice being encountered a subroutine before its others.
    pub fn gain_subroutine(&mut self, effects: &'static [Effect], events: &mut Vec<Event>) {
        if let Some(card) = self.encountered().filter(|ice| !self.is_blank(ice.id))
            && let Some(encounter) = &mut self.encounter
        {
            encounter.subroutines.insert(0, effects);
            encounter.broken.insert(0, false);
            encounter.printed = encounter.printed.start + 1..encounter.printed.end + 1;
            for (index, _) in &mut encounter.breaks {
                *index += 1;
            }
            events.push(Event::SubroutineGained {
                card,
                effects,
                last: false,
            });
        }
    }

    /// Whether the Runner has broken every subroutine of the ice they are
    /// encountering [6.5.7].
    pub fn has_fully_broken(&self) -> bool {
        let encounter = self.encounter.as_ref();
        encounter.is_some_and(|e| !e.broken.is_empty() && e.broken.iter().all(|broken| *broken))
    }

    pub fn end_encounter(&mut self) {
        let encounter = self.encounter.take();
        self.last_encounter = encounter.or(self.last_encounter.take());
        self.expire(Duration::Encounter);
    }

    /// The only card that has broken any of the encountered ice's subroutines,
    /// if there is just one [6.5.7b].
    pub fn sole_breaker(&self) -> Option<Card> {
        let breaks = &self.encounter.as_ref()?.breaks;
        let (_, first) = *breaks.first()?;
        breaks.iter().all(|(_, by)| *by == first).then_some(first)
    }

    /// How many more printed subroutines of the encountered ice can be broken,
    /// if the Corp has put a limit on that.
    pub fn most_to_break(&self) -> Option<usize> {
        if self.is_forbidden(Forbidden::BreakingPrinted) {
            return Some(0);
        }
        let encounter = self.encounter.as_ref()?;
        let ice = self.encountered()?;
        let run = self.run.as_ref();
        let mut constants = self.constants_of(ice);
        let is_limited = run.is_some_and(|run| run.limited.contains(&ice.id))
            || constants.any(|constant| match constant {
                Constant::BreaksLimitedWhile(condition) => self.holds(condition, ice.id),
                _ => false,
            });
        let printed = |(index, _): &&(usize, Card)| encounter.printed.contains(index);
        let broken = encounter.breaks.iter().filter(printed).count();
        is_limited.then(|| 1_usize.saturating_sub(broken))
    }

    /// The subroutines that this card could break next.
    pub fn unbroken(&self, by: Card) -> Vec<usize> {
        let encounter = self.encounter.as_ref();
        let (Some(encounter), Some(ice)) = (encounter, self.encountered()) else {
            return Vec::new();
        };
        let run = self.run.as_ref();
        if run.is_some_and(|run| run.cannot_break.contains(&by.id))
            || (by.def.side == Side::Runner && self.is_unbreakable(ice.id))
            || (!by.def.is(Subtype::Icebreaker) && self.only_icebreakers_break())
        {
            return Vec::new();
        }
        let but = self.constants_of(ice).find_map(|constant| match constant {
            Constant::BreaksLimited(but) => Some(*but),
            _ => None,
        });
        let is_limited = |card: &Card| but.is_some_and(|but| !card.def.is(but));
        let mut breaks = encounter.breaks.iter();
        let full = is_limited(&by)
            && breaks.any(|(index, with)| encounter.printed.contains(index) && is_limited(with));
        let full = full || self.most_to_break() == Some(0);
        (0..encounter.broken.len())
            .filter(|index| !encounter.broken[*index])
            .filter(|index| !(full && encounter.printed.contains(index)))
            .collect()
    }

    /// Whether a card keeps everything but icebreakers from breaking
    /// subroutines.
    fn only_icebreakers_break(&self) -> bool {
        let mut active = self.active_cards(Side::Corp);
        active.any(|card| {
            let mut constants = card.def.constants();
            constants.any(|constant| *constant == Constant::OnlyIcebreakersBreak)
        })
    }

    /// Whether a card keeps the Runner's cards from breaking subroutines on this
    /// ice.
    pub fn is_unbreakable(&self, ice: ObjectId) -> bool {
        let guards = |card: &Card| {
            let mut constants = card.def.constants();
            constants.any(|constant| *constant == Constant::ChosenUnbreakable)
        };
        self.chosen_cards.iter().any(|(by, chosen)| {
            let mut active = self.active_cards(Side::Corp);
            *chosen == ice && active.any(|card| card.id == *by && guards(&card))
        })
    }

    pub fn break_subroutine(&mut self, index: usize, by: Card, events: &mut Vec<Event>) {
        let card = self.encountered().expect("ice is being encountered").id;
        let encounter = self.encounter.as_mut();
        let encounter = encounter.expect("ice is being encountered");
        encounter.broken[index] = true;
        encounter.breaks.push((index, by));
        events.push(Event::SubroutineBroken { card, index, by });
    }

    /// The next unbroken subroutine to resolve, which then has had its turn.
    pub fn next_subroutine(
        &mut self,
        events: &mut Vec<Event>,
    ) -> Option<(Card, &'static [Effect])> {
        let ice = self.encountered()?;
        let encounter = self.encounter.as_mut()?;
        let index =
            (encounter.next..encounter.broken.len()).find(|index| !encounter.broken[*index])?;
        encounter.next = index + 1;
        let effects = encounter.subroutines[index];
        let effects = self.softened().unwrap_or(effects);
        events.push(Event::SubroutineResolved {
            card: ice,
            index,
            effects,
        });
        self.note_subroutine(events);
        Some((ice, effects))
    }

    pub fn succeed(&mut self, events: &mut Vec<Event>) {
        let run = self.run_mut();
        run.reached = true;
        run.successful = true;
        let server = run.server;
        events.push(Event::RunSucceeded { server });
    }

    /// Whether a card keeps a run on this server from being successful.
    pub fn denies_success(&self, server: ServerId) -> bool {
        let denied = self.is_forbidden(Forbidden::Success);
        denied
            || self.server(server).root.iter().any(|installed| {
                let mut constants = self.constants_of(installed.card);
                installed.is_faceup() && constants.any(|c| *c == Constant::NoSuccessHere)
            })
    }

    /// Returns how many cards in Archives that turned face up.
    pub fn begin_breach(&mut self, server: ServerId, events: &mut Vec<Event>) -> usize {
        let extra = self.run.iter().flat_map(|run| &run.extra_access);
        let extra = extra.filter(|(breached, _)| *breached == server);
        let extra: usize = extra.map(|(_, cards)| cards).sum();
        let root = self.server(server).root.iter();
        let at_first = root.map(|installed| installed.card.id).collect();
        self.breach = Some(Breach {
            server,
            has_hosted: Vec::new(),
            random_left: 1 + extra,
            accessed: Vec::new(),
            at_first,
        });
        events.push(Event::Breached { server });
        let mut turned_up = 0;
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
            turned_up = turned.len();
            if turned_up > 0 {
                events.push(Event::ArchivesTurnedUp { cards: turned });
            }
        }
        turned_up
    }

    /// The card that lets the Runner access no more than what they have in this
    /// breach, if one does. They may still access that card itself.
    fn limits_accesses(&self, server: ServerId, breach: &Breach) -> Option<ObjectId> {
        let root = self.servers.iter().filter(|other| other.id == server);
        let root = root.flat_map(|server| &server.root);
        let rezzed = root.filter(|installed| installed.is_faceup());
        let rezzed = rezzed.map(|installed| installed.card);
        let trashed = self.outlasting.iter().filter(|(_, was)| *was == server);
        let mut cards = rezzed.chain(trashed.map(|(card, _)| *card));
        cards.find_map(|card| {
            let others = breach.accessed.iter().filter(|a| a.card.id != card.id);
            let others = others.count();
            let mut constants = self.constants_of(card);
            let full = |c: &Constant| matches!(c, Constant::AccessesHere(most) if others >= *most);
            constants.any(full).then_some(card.id)
        })
    }

    /// Lets the Runner access more cards from HQ or R&D, in this breach or the
    /// one to come. That is of the attacked server, unless `source` has them
    /// breach another.
    pub fn access_more(&mut self, cards: usize, source: ObjectId) {
        match (&mut self.breach, &mut self.run) {
            (Some(breach), _) => breach.random_left += cards,
            (None, Some(run)) => {
                let other = run.breaches.filter(|_| run.by == Some(source));
                let server = other.unwrap_or(run.server);
                run.extra_access.push((server, cards));
            }
            (None, None) => {}
        }
    }

    /// What the Runner can access next [7.4].
    pub fn candidates(&self) -> Vec<Candidate> {
        let Some(breach) = &self.breach else {
            return Vec::new();
        };
        let new = |card: &Card| !breach.has_accessed(card.id);
        let corp = &self.players[Side::Corp];
        // A remote is gone once its last card leaves.
        let root = self
            .servers
            .iter()
            .filter(|server| server.id == breach.server);
        let mut candidates: Vec<Candidate> = root
            .flat_map(|server| &server.root)
            .map(|installed| installed.card)
            .filter(new)
            .map(|card| Candidate::Card(card.id))
            .collect();
        match breach.server {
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
        if let Some(limit) = self.limits_accesses(breach.server, breach) {
            candidates.retain(|candidate| *candidate == Candidate::Card(limit));
        }
        if let Some(run) = &self.run {
            let is = |candidate: &Candidate, id| *candidate == Candidate::Card(id);
            candidates.retain(|c| run.access_only.is_none_or(|only| is(c, only)));
            candidates.retain(|c| !run.access_not.iter().any(|id| is(c, *id)));
        }
        candidates
    }

    /// Whether the Runner may leave this without accessing it, because it was
    /// installed in the root during the breach.
    pub fn is_newcomer(&self, candidate: Candidate) -> bool {
        match (candidate, &self.breach) {
            (Candidate::Card(id), Some(breach)) => {
                self.find_installed(id).is_some() && !breach.at_first.contains(&id)
            }
            _ => false,
        }
    }

    pub fn access(&mut self, candidate: Candidate, events: &mut Vec<Event>) -> Accessed {
        let breach = self.breach.as_ref().expect("a server is being breached");
        let server = breach.server;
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
                    spares_agendas: false,
                },
                |installed| Accessed {
                    card: installed.card,
                    from: AccessedFrom::Root,
                    server,
                    spares_agendas: false,
                },
            ),
            Candidate::FromHand => {
                let cards: Vec<&Card> = corp.hand.iter().filter(new).collect();
                Accessed {
                    card: *cards[self.rng.index(cards.len())],
                    from: AccessedFrom::Hand,
                    server,
                    spares_agendas: false,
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
                spares_agendas: false,
            },
        };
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
            spares_agendas: false,
        };
        self.accessing = Some(accessed);
        events.push(Event::Accessed {
            card: accessed.card.into(),
            server: ServerId::Hq,
            from_deck: false,
        });
    }

    /// Accesses a card that an effect picked, in a root or set aside from R&D.
    pub fn access_picked(
        &mut self,
        id: ObjectId,
        spares_agendas: bool,
        events: &mut Vec<Event>,
    ) -> Option<Accessed> {
        let installed = self.find_installed(id).map(|installed| installed.card);
        let accessed = match (installed, self.whereabouts(id)) {
            (Some(card), Some(server)) => Accessed {
                card,
                from: AccessedFrom::Root,
                server,
                spares_agendas,
            },
            _ => Accessed {
                card: self.looked_at(Side::Runner).find(|card| card.id == id)?,
                from: AccessedFrom::Deck,
                server: ServerId::Rd,
                spares_agendas,
            },
        };
        self.accessing = Some(accessed);
        self.picked_accesses.push(id);
        events.push(Event::Accessed {
            card: accessed.card.into(),
            server: accessed.server,
            from_deck: false,
        });
        Some(accessed)
    }

    fn breach_mut(&mut self) -> &mut Breach {
        let breach = self.breach.as_mut();
        breach.expect("a server is being breached")
    }

    pub fn is_accessing(&self, id: ObjectId) -> bool {
        self.accessing
            .is_some_and(|accessed| accessed.card.id == id)
    }

    /// A card that has moved is no longer the one being accessed [7.1.7].
    pub fn lose_moved_access(&mut self) {
        let card = self.accessing.map(|accessed| accessed.card.id);
        if card.is_some_and(|card| self.locate(card).is_none()) {
            self.accessing = None;
        }
    }

    /// Takes the accessed card from wherever it is.
    pub fn remove_accessed(&mut self) -> &'static CardDef {
        let accessed = self.accessing.take().expect("a card is being accessed");
        self.leave(accessed.card.id).card.def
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
        self.note_trashed(accessed.id);
        if let Some(from) = self
            .accessing
            .filter(|from| from.from != AccessedFrom::Root)
        {
            let was = (accessed.id, Counters::default(), Some(from.server));
            self.this_turn.departed.push(was);
        }
        let def = self.remove_accessed();
        let card = new_object(&mut self.next_object, def);
        self.players[Side::Corp].bury(card, true);
        events.push(Event::Trashed {
            side: Side::Corp,
            card: card.into(),
            from_play: false,
            faceup: true,
        });
    }

    /// Puts the accessed card on one of the Runner's, face up.
    pub fn host_accessed(&mut self, on: ObjectId, events: &mut Vec<Event>) {
        let accessed = self.accessing.expect("a card is being accessed");
        self.accessing = None;
        self.put_onto(accessed.card.id, on, true, events);
    }

    /// Puts a card in Archives that the Runner was about to access on one of
    /// theirs, face up.
    pub fn host_instead(&mut self, id: ObjectId, on: ObjectId, events: &mut Vec<Event>) {
        self.breach_mut().has_hosted.push(on);
        self.put_onto(id, on, true, events);
    }

    pub fn steal(&mut self, events: &mut Vec<Event>) -> Card {
        let accessed = self.accessing.expect("an agenda is being accessed");
        let def = self.remove_accessed();
        let card = new_object(&mut self.next_object, def);
        self.players[Side::Runner].score_area.push(card);
        self.on_others.push((card.id, Counters::default()));
        let held_back = def.constants().find_map(|constant| match constant {
            Constant::StolenWithCounters(counters) => Some(*counters),
            _ => None,
        });
        if let Some(counters) = held_back.filter(|_| accessed.from != AccessedFrom::Discard) {
            self.place(card.id, Counter::Agenda, counters, events);
        }
        let points = self.worth(card);
        events.push(Event::Stolen { card, points });
        card
    }

    pub fn lose_credits(&mut self, side: Side, amount: u32, events: &mut Vec<Event>) {
        let amount = amount.min(self.pool(side));
        self.players[side].credits -= amount;
        self.just_lost = amount;
        if amount > 0 {
            events.push(Event::CreditsLost { side, amount });
        }
    }

    /// The Runner is done accessing cards. What they trashed stops working now
    /// if there is no run that it could go on working for.
    pub fn end_breach(&mut self) {
        self.breach = None;
        if self.run.is_none() {
            self.outlasting.clear();
        }
    }

    /// Finishes the run and returns it.
    pub fn end_run(&mut self, events: &mut Vec<Event>) -> Run {
        self.end_encounter();
        self.accessing = None;
        self.breach = None;
        self.expire(Duration::Run);
        self.protected.clear();
        let run = self.run.take().expect("a run is in progress");
        let is_there = self.servers.iter().any(|server| server.id == run.server);
        self.last_run.unsuccessful = !run.reached && is_there;
        events.push(Event::RunEnded {
            server: run.server,
            successful: run.successful,
        });
        run
    }
}
