//! Plays the Runner well enough to practise against: builds a rig, watches its
//! money, and runs when what is inside is worth what it costs to get there.
//!
//! Everything is weighed in credits. A click spent on the basic action is worth
//! 1, so anything worth less than that is not done.

mod harm;
mod running;

use std::collections::HashMap;

use icebreach_engine::ability::{
    Amount, Constant, Do, Filter, Install, Price, Purpose, Which, Zone,
};
use icebreach_engine::{
    Ability, Candidate, Card, CardDef, CardType, Cards, Choice, Cost, Counter, Decision,
    DecisionKind, Destination, Effect, Event, Game, IceKind, InstalledView, ObjectId, RunPlan,
    ServerId, ServerView, Side, Subtype, View,
};

use self::harm::{best_tactic, worth_bypassing};
use crate::plan::is_encounter;
use crate::reading;
use crate::scoreboard::Player;
use crate::tactics::Tactic;
use crate::worth::{self, CARD, Scales};

/// What kind of Runner this is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Habits {
    /// What an agenda point is worth.
    point: f32,
    /// How much a card the Corp hid in a remote looks like an agenda, where 1
    /// is a fair guess.
    suspicion: f32,
    /// How much it fears ice it has not seen, where 1 is a fair guess.
    fear: f32,
    /// The fewest cards it wants in the grip to face such ice.
    grip: usize,
    /// How much it likes to build its board, where 1 is what that is worth.
    building: f32,
}

impl Habits {
    const BALANCED: Self = Self {
        point: 6.0,
        suspicion: 1.0,
        fear: 1.0,
        grip: 3,
        building: 1.0,
    };
    const BOLD: Self = Self {
        point: 8.0,
        suspicion: 1.25,
        fear: 0.5,
        grip: 2,
        building: 0.85,
    };
    const CAREFUL: Self = Self {
        point: 5.0,
        suspicion: 0.8,
        fear: 1.5,
        grip: 4,
        building: 1.4,
    };
}

impl Default for Habits {
    fn default() -> Self {
        Self::BALANCED
    }
}

/// The practice Runner, and what it remembers from earlier accesses.
#[derive(Clone, Debug, Default)]
pub struct Runner {
    habits: Habits,
    /// Cards seen in remotes, which may be face down again.
    known: HashMap<ObjectId, &'static CardDef>,
    /// How many cards on top of R&D it has already seen and left there.
    seen_in_rd: usize,
    /// How many cards in HQ it has probably already seen.
    seen_in_hq: usize,
    /// The server being breached, and how many cards it accessed from R&D.
    breach: Option<(ServerId, usize)>,
    /// The servers it breached this turn.
    breached: Vec<ServerId>,
    /// What it has made up its mind to do about the ice it is at.
    tactic: Option<Tactic>,
}

impl Player for Runner {
    fn answer(&mut self, game: &Game) -> Option<Choice> {
        let decision = game.decision().filter(|d| d.side == Side::Runner)?;
        if let [only] = decision.options[..] {
            return Some(only);
        }
        if let Some(most) = reading::most_from_card(&decision.options) {
            return Some(most);
        }
        let view = game.view(Side::Runner);
        if is_encounter(&view, decision) {
            let run = view.run.as_ref()?;
            let tactic = self.tactic.take().or_else(|| {
                let thinking = self.thinking(game, &view, decision);
                let inside = thinking.worth_of_breaching(run.bound_for, 0);
                best_tactic(&view, inside).map(|(tactic, _)| tactic)
            });
            let Some(mut tactic) = tactic else {
                // The ice was trashed while they were at it.
                return Some(Choice::Pass);
            };
            let next = tactic.next(&view, decision);
            self.tactic = Some(tactic);
            return Some(next);
        }
        let choice = self.thinking(game, &view, decision).choose(decision.kind);
        choice
            .filter(|choice| decision.options.contains(choice))
            .or_else(|| decision.options.first().copied())
    }

    fn saw(&mut self, event: &Event) {
        match event {
            Event::TurnBegan { .. } => self.breached.clear(),
            Event::IceEncountered { .. } => self.tactic = None,
            Event::Breached { server } => {
                self.breach = Some((*server, 0));
                self.breached.push(*server);
            }
            Event::RunEnded { .. } => {
                self.breach = None;
                self.tactic = None;
            }
            Event::Accessed { card, server, .. } => {
                if let Some(card) = card.known.filter(|_| server.is_remote()) {
                    self.known.insert(card.id, card.def);
                }
                match &mut self.breach {
                    Some((ServerId::Rd, depth)) => {
                        *depth += 1;
                        self.seen_in_rd = self.seen_in_rd.max(*depth);
                    }
                    Some((ServerId::Hq, _)) => self.seen_in_hq += 1,
                    _ => {}
                }
            }
            Event::Stolen { .. }
            | Event::Trashed {
                side: Side::Corp, ..
            } => match &mut self.breach {
                Some((ServerId::Rd, depth)) => {
                    *depth = depth.saturating_sub(1);
                    self.seen_in_rd = self.seen_in_rd.saturating_sub(1);
                }
                Some((ServerId::Hq, _)) => self.seen_in_hq = self.seen_in_hq.saturating_sub(1),
                _ => {}
            },
            Event::Shuffled { side: Side::Corp } => self.seen_in_rd = 0,
            Event::Drew {
                side: Side::Corp,
                cards,
            } => {
                let drawn = match cards {
                    Cards::Known(cards) => cards.len(),
                    Cards::Hidden(cards) => *cards,
                };
                self.seen_in_rd = self.seen_in_rd.saturating_sub(drawn);
            }
            // Whatever leaves HQ may well be a card it has seen there.
            Event::Installed {
                side: Side::Corp, ..
            }
            | Event::Played {
                side: Side::Corp, ..
            }
            | Event::Discarded {
                side: Side::Corp, ..
            } => self.seen_in_hq = self.seen_in_hq.saturating_sub(1),
            _ => {}
        }
    }
}

impl Runner {
    /// One of each kind.
    #[must_use]
    pub fn kinds() -> [Self; 3] {
        [Self::default(), Self::bold(), Self::careful()]
    }

    /// The same memories, but another kind of Runner.
    pub(crate) fn as_kind(&self, kind: usize) -> Self {
        let kinds = [Habits::BALANCED, Habits::BOLD, Habits::CAREFUL];
        Self {
            habits: kinds[kind % kinds.len()],
            ..self.clone()
        }
    }

    /// Runs early and often, and believes that everything is an agenda.
    #[must_use]
    pub fn bold() -> Self {
        Self {
            habits: Habits::BOLD,
            ..Self::default()
        }
    }

    /// Builds its board first, and is slow to run into the unknown.
    #[must_use]
    pub fn careful() -> Self {
        Self {
            habits: Habits::CAREFUL,
            ..Self::default()
        }
    }

    const fn thinking<'a>(
        &'a self,
        game: &'a Game,
        view: &'a View,
        decision: &'a Decision,
    ) -> Thinking<'a> {
        Thinking {
            memory: self,
            game,
            view,
            options: decision.options.as_slice(),
        }
    }
}

/// One decision.
struct Thinking<'a> {
    memory: &'a Runner,
    game: &'a Game,
    view: &'a View,
    options: &'a [Choice],
}

impl Thinking<'_> {
    fn choose(&self, kind: DecisionKind) -> Option<Choice> {
        match kind {
            DecisionKind::Mulligan => Some(self.mulligan()),
            DecisionKind::Action => self.action(),
            DecisionKind::Server => {
                let best = self.best_run(f32::MIN);
                let optional = self.options.contains(&Choice::Pass);
                let good = best.filter(|(_, worth)| !optional || *worth > 0.0);
                good.map(|(choice, _)| choice)
                    .or_else(|| optional.then_some(Choice::Pass))
            }
            DecisionKind::Detour => self.best(|choice| match choice {
                Choice::Run(server) => self.worth_of_breaching(server, 0) - 1.0,
                _ => {
                    let run = self.view.run.as_ref();
                    run.map_or(0.0, |run| self.worth_of_breaching(run.bound_for, 0))
                }
            }),
            // It softens ice, so it belongs where there is some.
            DecisionKind::NameServer => self.best(|choice| match choice {
                Choice::Server(id) => {
                    let server = self.view.servers.iter().find(|server| server.id == id);
                    let ice = server.map_or(0, |server| server.ice.len().min(3));
                    self.worth_of_breaching(id, 0) + ice as f32
                }
                _ => 0.0,
            }),
            DecisionKind::Steal => Some(Choice::Steal),
            DecisionKind::JackOut => Some(self.jack_out()),
            DecisionKind::Pay => self.pay(),
            DecisionKind::Access => self.access(),
            DecisionKind::TrashAccessed => Some(self.trash_accessed()),
            DecisionKind::Discard | DecisionKind::TrashFromHand => self.best(|choice| {
                let card = self.view.own.hand.iter().find(|card| match choice {
                    Choice::Discard(id) => card.id == id,
                    _ => false,
                });
                card.map_or(0.0, |card| -self.worth_keeping(*card))
            }),
            DecisionKind::MakeRoom => self.make_room(),
            DecisionKind::Install => self.best(|choice| match choice {
                Choice::Install { card: id, at } => {
                    let own = &self.view.own;
                    let card = self.at_hand().chain(own.discard.iter().copied());
                    let card = card
                        .chain(own.hand.iter().copied())
                        .find(|card| card.id == id);
                    let card = card.filter(|card| !self.is_lent(card.def));
                    card.map_or(0.0, |card| self.worth_of_installing(card.def, at))
                }
                _ => 0.5,
            }),
            // What is spent on it is there for nothing else.
            DecisionKind::PreventDamage(..) | DecisionKind::PreventAbility => {
                let prevents = |choice: &&Choice| matches!(choice, Choice::Prevent(_));
                self.options.iter().find(prevents).copied()
            }
            DecisionKind::Trigger => {
                let wanted = |choice: &&Choice| match choice {
                    Choice::Trigger(id) => self.wants_to_use(*id),
                    _ => false,
                };
                let wanted = self.options.iter().copied().find(|choice| wanted(&choice));
                wanted.or_else(|| self.options.last().copied())
            }
            DecisionKind::Target => self.target(),
            DecisionKind::Option => self.option(),
            DecisionKind::Window => Some(self.window()),
            DecisionKind::Bid => {
                let most = self.options.len().saturating_sub(1);
                let most = u32::try_from(most).unwrap_or(0);
                Some(Choice::Bid(reading::whim(self.view, most)))
            }
            // What it takes to get away, if that leaves enough to go on with.
            DecisionKind::PayAsMany => self.options.last().copied(),
            DecisionKind::Name => self.name(),
            DecisionKind::Trace { own, other } => {
                let needed = Choice::Bid(other.saturating_sub(own));
                let cheap = other.saturating_sub(own) <= self.view.own.credits / 2;
                let away = cheap && self.options.contains(&needed);
                Some(if away { needed } else { Choice::Bid(0) })
            }
            DecisionKind::EndTurn
            | DecisionKind::Rez
            | DecisionKind::Subroutine
            | DecisionKind::Tags
            | DecisionKind::Break
            | DecisionKind::SplitPayment
            | DecisionKind::Play
            | DecisionKind::Root
            | DecisionKind::Score
            | DecisionKind::Forfeit => None,
            DecisionKind::Search => self.best(|choice| {
                let found = self.view.own.searching.iter().find(|card| match choice {
                    Choice::Target(id) => card.id == id,
                    _ => false,
                });
                found.map_or(0.0, |card| {
                    1.0 + self
                        .worth_of_installing(card.def, Destination::Rig)
                        .max(0.0)
                })
            }),
        }
    }

    /// Whether a card would only be installed for this run.
    fn is_lent(&self, def: &CardDef) -> bool {
        let asked = self.game.decision().and_then(|decision| decision.asked_by);
        matches!(asked.map(|asked| asked.effect), Some(Effect::Install(install))
            if is_soon_gone(install, def))
    }

    /// Installs what waits on another card if it is worth having.
    fn window(&self) -> Choice {
        let installs = self.options.iter().find(|choice| {
            let Choice::UsePaid { card, ability } = choice else {
                return false;
            };
            let mut rig = self.view.rig.iter().filter_map(|card| card.card.known);
            let ability = rig
                .find(|known| known.id == *card)
                .and_then(|known| known.def.abilities.get(*ability));
            let effects = ability.map_or(&[][..], Ability::effects);
            effects.iter().any(|effect| match effect {
                Effect::Install(install) => self.best_install(install) > 0.0,
                _ => false,
            })
        });
        installs.copied().unwrap_or(Choice::Pass)
    }

    /// Cards that can be played and installed: the grip, and any on a card that
    /// treats them as if they were there.
    fn at_hand(&self) -> impl Iterator<Item = Card> + Clone {
        let own = self.view.hosted.iter().filter(|hosted| {
            let installed = self.view.rig.iter().find(|card| card.card.id == hosted.on);
            let def = installed
                .and_then(|card| card.card.known)
                .map(|card| card.def);
            let as_in_hand = |a: &Ability| matches!(a, Ability::Always(Constant::HostedAsInHand));
            hosted.side == Side::Runner
                && def.is_some_and(|def| def.abilities.iter().any(as_in_hand))
        });
        let own = own.filter_map(|hosted| hosted.card.known);
        self.view.own.hand.iter().copied().chain(own)
    }

    /// What installing the best card that this allows is worth, with whatever
    /// else comes of it.
    fn best_install(&self, install: &Install) -> f32 {
        let own = &self.view.own;
        let mut worth: Vec<f32> = Vec::new();
        for zone in &install.from {
            let cards: Vec<Card> = match zone {
                Zone::Hand => own.hand.clone(),
                Zone::Discard => own.discard.clone(),
                Zone::OnThis => self.at_hand().skip(own.hand.len()).collect(),
                _ => Vec::new(),
            };
            let fitting = cards.iter().filter(|c| reading::fits(&install.like, c.def));
            let fitting = fitting.filter(|c| !is_soon_gone(install, c.def));
            worth.extend(fitting.map(|card| {
                let less = match install.price {
                    Price::Full | Price::More(_) => 0,
                    Price::Less(less) => less.min(card.def.cost),
                    Price::LessEach(count) => {
                        let less = reading::amount(self.view, Amount::Each(1, count), None);
                        less.min(card.def.cost)
                    }
                    Price::Free | Price::NoCredits => card.def.cost,
                };
                let at = Destination::Rig;
                self.worth_of_installing(card.def, at) + less as f32
            }));
        }
        worth.sort_by(|a, b| b.total_cmp(a));
        let each = worth
            .iter()
            .take(install.up_to)
            .filter(|worth| **worth > 0.0);
        let worth: f32 = each.sum();
        // Damage takes a card at random, and the grip must not run out.
        let damage = install.then.iter().map(|effect| match effect {
            Effect::Damage(_, amount) => amount.least(),
            _ => 0,
        });
        let damage = damage.sum::<u32>();
        if damage as usize + 2 > self.grip() && damage > 0 {
            return 0.0;
        }
        (worth - damage as f32 * CARD).max(0.0)
    }

    /// What is gained from the cards that these instructions install.
    fn installs(&self, effects: &[Effect]) -> f32 {
        let installs = effects.iter().map(|effect| match effect {
            // Nobody knows yet what they will be.
            Effect::Install(install) if install.from[..] == [Zone::JustDiscarded] => 0.0,
            // The scales have already given it 1.
            Effect::Install(install) => self.best_install(install) - 1.0,
            _ => 0.0,
        });
        installs.sum()
    }

    /// The installed card that is best turned into money, and what that is
    /// worth more than keeping it.
    fn best_to_sell(&self, options: impl Fn(ObjectId) -> bool) -> Option<(ObjectId, f32)> {
        let sold = self.view.rig.iter().filter_map(|installed| {
            let card = installed.card.known.filter(|card| options(card.id))?;
            let kinds = broken_kinds(card.def);
            let same = |def: &&CardDef| broken_kinds(def) == kinds;
            let keep = if kinds.is_empty() {
                self.scales().having(card.def, Some(installed)).max(1.0)
            } else if self.rig().filter(same).count() > 1 {
                0.0
            } else {
                12.0
            };
            Some((card.id, card.def.cost as f32 + CARD - keep))
        });
        sold.max_by(|(_, a), (_, b)| a.total_cmp(b))
    }

    /// Whether an ability does enough now to be worth using. Only those that
    /// use the card up have to wait for a better moment.
    fn wants_to_use(&self, id: ObjectId) -> bool {
        let rig = self.view.rig.iter().filter_map(|card| card.card.known);
        let Some(card) = rig.clone().find(|card| card.id == id) else {
            return true;
        };
        let abilities = card.def.abilities.iter();
        let runs = abilities.clone().filter_map(|ability| match ability {
            Ability::When { effects, .. } => effects.iter().find_map(|effect| match effect {
                Effect::Run(plan) => Some(plan),
                _ => None,
            }),
            _ => None,
        });
        // A run that costs no click is still only as good as what is there.
        let mut dull = runs.map(|plan| {
            let servers = self.view.servers.iter().map(|server| server.id);
            let servers = servers.filter(|server| plan.servers.include(*server));
            servers
                .map(|server| self.worth_of_breaching(server, 0))
                .fold(0.0, f32::max)
                < 1.0
        });
        if dull.any(|dull| dull) {
            return false;
        }
        let mut effects = abilities.flat_map(Ability::effects).flat_map(Effect::all);
        effects.all(|effect| match effect {
            Effect::Bypass => self.view.run.as_ref().is_none_or(|run| {
                let inside = self.worth_of_breaching(run.bound_for, 0);
                worth_bypassing(self.view, inside)
            }),
            Effect::Pick(pick) if pick.then == Do::Derez => {
                self.rezzed(&pick.like).any(|(_, cost)| cost >= 3)
            }
            Effect::Pay { costs, .. } if costs.contains(&Cost::TrashAnother) => self
                .best_to_sell(|other| other != id)
                .is_some_and(|(_, gain)| gain > 0.5),
            // Another tag makes little difference to someone who has one.
            Effect::Pay { costs, .. }
                if costs.iter().any(|cost| matches!(cost, Cost::TakeTags(_))) =>
            {
                self.view.tags > 0 || self.is_desperate()
            }
            Effect::Pay { costs, .. } if costs.contains(&Cost::TrashHardwareFromHand) => false,
            Effect::Pay { costs, .. }
                if costs
                    .iter()
                    .any(|cost| matches!(cost, Cost::HostFacedown(_))) =>
            {
                let hand = self.view.own.hand.iter();
                hand.map(|card| self.worth_keeping(*card))
                    .any(|worth| worth < 2.0)
            }
            Effect::Pick(pick) if matches!(pick.then, Do::SwapWith(_)) => false,
            _ => true,
        })
    }

    /// The Corp's rezzed cards of this kind, and what they cost to rez.
    fn rezzed<'a>(&'a self, like: &'a Filter) -> impl Iterator<Item = (ObjectId, u32)> + 'a {
        let rezzed = self.view.in_servers().filter(|card| card.faceup);
        let known = rezzed.filter_map(|installed| installed.card.known);
        known
            .filter(|card| reading::fits(like, card.def))
            .map(|card| (card.id, card.def.cost))
    }

    /// Derezzes whatever costs the Corp most.
    fn target(&self) -> Option<Choice> {
        let Some(asked) = self.game.decision()?.asked_by else {
            // It is what a card costs to use.
            let offered = |id| self.options.contains(&Choice::Target(id));
            let from_hand = self.view.own.hand.iter().filter(|card| offered(card.id));
            let missed = |card: &&Card| self.worth_keeping(**card);
            let least = from_hand.min_by(|a, b| missed(a).total_cmp(&missed(b)));
            if let Some(card) = least {
                return Some(Choice::Target(card.id));
            }
            return self.best_to_sell(offered).map(|(id, _)| Choice::Target(id));
        };
        if let Effect::TrashUnlessPaid(_, price) = asked.effect {
            return Some(self.save(*price));
        }
        let Effect::Pick(pick) = asked.effect else {
            return None;
        };
        if pick.then == Do::PutOnBottom && pick.from[..] == [Zone::LookedAt] {
            return self.worst_seen();
        }
        if pick.then == Do::Choose && pick.from[..] == [Zone::Installed(Side::Runner)] {
            return self.most_common_cost();
        }
        if pick.then == Do::AddToHand && pick.like == Filter::Unrezzed {
            return self.most_in_the_way();
        }
        if matches!(pick.then, Do::Access { .. }) {
            return self.best_to_access();
        }
        if !matches!(pick.then, Do::Derez | Do::Trash) {
            return None;
        }
        let rezzed = self
            .rezzed(&pick.like)
            .map(|(id, cost)| (Choice::Target(id), cost));
        let offered = rezzed.filter(|(choice, _)| self.options.contains(choice));
        offered
            .max_by_key(|(_, cost)| *cost)
            .map(|(choice, _)| choice)
    }

    /// Which card to pay for so that it stays, if any is worth that much.
    fn save(&self, price: u32) -> Choice {
        let known = self.view.rig.iter().filter_map(|card| card.card.known);
        let offered = known.filter(|card| self.options.contains(&Choice::Target(card.id)));
        let worth = offered.map(|card| (card.id, worth::in_rig(card.def)));
        let best = worth.max_by(|(_, a), (_, b)| a.total_cmp(b));
        match best {
            Some((id, worth)) if worth > price as f32 => Choice::Target(id),
            _ => Choice::Done,
        }
    }

    /// The card to get rid of among those from the top of the stack. If none has
    /// to go, one that is no use at all.
    fn worst_seen(&self) -> Option<Choice> {
        let seen = self.view.own.searching.iter();
        let offered = seen.filter(|card| self.options.contains(&Choice::Target(card.id)));
        let worth = offered.map(|card| (card.id, self.worth_keeping(*card)));
        let (id, worth) = worth.min_by(|(_, a), (_, b)| a.total_cmp(b))?;
        let optional = self.options.contains(&Choice::Done);
        let stays = optional && worth >= 1.0;
        Some(if stays {
            Choice::Done
        } else {
            Choice::Target(id)
        })
    }

    /// An installed card that costs as much as the most others do.
    fn most_common_cost(&self) -> Option<Choice> {
        let known = self.view.rig.iter().filter_map(|card| card.card.known);
        self.best(|choice| {
            let chosen = known.clone().find(|card| choice == Choice::Target(card.id));
            let cost = chosen.map(|card| card.def.cost);
            known
                .clone()
                .filter(|card| Some(card.def.cost) == cost)
                .count() as f32
        })
    }

    /// The agenda to name: one that was seen where it can be found, or else the
    /// one with the most points.
    fn name(&self) -> Option<Choice> {
        let roots = self.view.servers.iter().flat_map(|server| &server.root);
        let seen: Vec<_> = roots.filter_map(|card| self.known(card)).collect();
        self.best(|choice| {
            let Choice::Name(name) = choice else {
                return f32::MIN;
            };
            let found = seen.iter().any(|def| def.name() == name);
            let def = icebreach_engine::cards::find(name.id());
            let points = def.map_or(0, CardDef::points) as f32;
            points + if found { 10.0 } else { 0.0 }
        })
    }

    /// The card most worth accessing, among those a card lets the Runner pick
    /// from: the most points, then whatever the Corp would miss most.
    fn best_to_access(&self) -> Option<Choice> {
        self.best(|choice| {
            let Choice::Target(id) = choice else {
                return 0.0;
            };
            let installed = self.view.servers.iter().flat_map(|server| &server.root);
            let installed = installed.clone().find(|card| card.card.id == id);
            let mut seen = self.view.own.searching.iter();
            let def = match installed {
                Some(installed) => self.known(installed),
                None => seen.find(|card| card.id == id).map(|card| card.def),
            };
            match def {
                Some(def) if reading::is_trap(def) => -2.0,
                Some(def) => match points(def) {
                    Some(points) => 10.0 * points as f32,
                    None => self.worth_of_trashing(def, installed).max(0.1),
                },
                None => 1.0,
            }
        })
    }

    /// The Corp's unrezzed card that cost most to put there: whatever has been
    /// advanced, then what is in a remote server, then ice.
    fn most_in_the_way(&self) -> Option<Choice> {
        let worth = |id: ObjectId| {
            self.view.servers.iter().find_map(|server| {
                let mut root = server.root.iter();
                let inside = root.find(|card| card.card.id == id).map(|card| {
                    let advanced = card.counters[Counter::Advancement] as f32;
                    3.0 + advanced * 2.0
                });
                let ice = server.ice.iter().find(|ice| ice.card.id == id);
                inside.or_else(|| ice.map(|ice| 1.0 + ice.counters[Counter::Advancement] as f32))
            })
        };
        self.best(|choice| match choice {
            Choice::Target(id) => worth(id).unwrap_or(0.0),
            _ => 0.0,
        })
    }

    fn option(&self) -> Option<Choice> {
        let asked = self.game.decision()?.asked_by?;
        let Effect::OneOf { options, .. } = asked.effect else {
            return None;
        };
        self.best(|choice| match choice {
            Choice::Option(index) => {
                self.scales()
                    .effects(&options[index].effects, asked.card.def, None)
            }
            _ => f32::MIN,
        })
    }

    fn best(&self, worth: impl Fn(Choice) -> f32) -> Option<Choice> {
        let weighed = self.options.iter().map(|choice| (*choice, worth(*choice)));
        weighed
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(choice, _)| choice)
    }

    fn credits(&self) -> u32 {
        self.view.own.credits
    }

    fn grip(&self) -> usize {
        self.view.own.hand.len()
    }

    const fn scales(&self) -> Scales<'_> {
        Scales::new(self.view, Side::Runner)
    }

    /// Whether a card by this name is installed.
    fn has(&self, def: &CardDef) -> bool {
        self.rig().any(|installed| installed.id == def.id)
    }

    /// Every ability on the Runner's side of the table.
    fn abilities(&self) -> impl Iterator<Item = &'static Ability> {
        let identity = self.view.own.identity;
        let cards = self.rig().chain([identity.def]);
        cards.flat_map(|def| &def.abilities)
    }

    fn rig(&self) -> impl Iterator<Item = &'static CardDef> {
        let known = self.view.rig.iter().filter_map(|card| card.card.known);
        known.map(|card| card.def)
    }

    fn server(&self, id: ServerId) -> Option<&ServerView> {
        self.view.servers.iter().find(|server| server.id == id)
    }

    /// What an installed Corp card is, if it is face up or was seen before.
    fn known(&self, installed: &InstalledView) -> Option<&'static CardDef> {
        let seen = || self.memory.known.get(&installed.card.id).copied();
        installed.card.known.map(|card| card.def).or_else(seen)
    }

    /// Whether the Corp is about to win unless something is done.
    fn is_desperate(&self) -> bool {
        self.view.opponent.points + 2 >= self.view.opponent.points_to_win
    }

    /// Keeps a hand that can pay for itself.
    fn mulligan(&self) -> Choice {
        let hand = || self.view.own.hand.iter().map(|card| card.def);
        let money = hand().filter(|def| is_economy(def)).count();
        let breakers = hand().filter(|def| def.is_icebreaker()).count();
        if money >= 1 && money + breakers >= 2 {
            Choice::Keep
        } else {
            Choice::Mulligan
        }
    }

    fn action(&self) -> Option<Choice> {
        let build = self.best(|choice| self.worth(choice))?;
        let run = self.best_run(self.worth(build));
        run.map(|(run, _)| run).or(Some(build))
    }

    /// What an action that is not a run is worth.
    fn worth(&self, choice: Choice) -> f32 {
        let in_grip = |id| self.at_hand().find(|card| card.id == id);
        // Cards that start a run are weighed along with the other runs.
        let is_run = |card: &Card| run_plan(card, None).is_some();
        match choice {
            Choice::GainCredit => 1.0,
            Choice::Draw => self.worth_of_drawing(),
            Choice::RemoveTag => 3.5,
            Choice::Play(id) => in_grip(id)
                .filter(|card| !is_run(card))
                .map_or(0.0, |card| {
                    let installs = self.installs(reading::played(card.def));
                    self.scales().playing(card.def) + installs
                }),
            Choice::Install { card, at } => in_grip(card).map_or(0.0, |card| {
                self.worth_of_installing(card.def, at) * self.memory.habits.building
            }),
            Choice::Use { card: id, .. } if id == self.view.own.identity.id => {
                let abilities = self.view.own.identity.def.abilities.iter();
                let actions = abilities.filter_map(|ability| match ability {
                    Ability::Action { effects, .. } => Some(self.installs(effects) + 1.0),
                    _ => None,
                });
                // Installing it the usual way takes a click as well, so what
                // counts is what this adds.
                actions.sum::<f32>() + 0.1
            }
            Choice::Use { card: id, ability } => {
                let mut rig = self.view.rig.iter();
                let runs = |card: &Card| run_plan(card, Some(ability)).is_some();
                rig.find(|installed| installed.card.id == id)
                    .filter(|installed| !installed.card.known.as_ref().is_some_and(runs))
                    .map_or(0.0, |installed| self.scales().using(installed, ability))
            }
            _ => 0.0,
        }
    }

    /// Drawing is worth less the more there is to do already.
    fn worth_of_drawing(&self) -> f32 {
        if self.view.own.deck_size == 0 {
            return 0.0;
        }
        let each = match self.grip() {
            0 | 1 => 3.0,
            2 => 2.2,
            3 => 1.6,
            4 => 1.1,
            _ => 0.3,
        };
        // A card may draw more the first time each turn, and drawing first is as
        // good a guess as any at whether that has been used.
        let first = self.abilities().find_map(|ability| match ability {
            Ability::Always(Constant::FirstBasicDraw(cards)) => Some(*cards),
            _ => None,
        });
        match first {
            Some(cards) if self.view.own.clicks == 4 => each * (0.3 + 0.7 * cards as f32),
            _ => each,
        }
    }

    fn worth_of_installing(&self, def: &CardDef, at: Destination) -> f32 {
        if def.unique && self.has(def) {
            return 0.0;
        }
        let memory = match def.card_type {
            CardType::Program { memory, .. } => memory,
            _ => 0,
        };
        if self.view.memory_used + memory > self.view.memory_limit {
            return 0.0;
        }
        if def.is(Subtype::Trojan) {
            return self.worth_of_a_trojan(def, at);
        }
        if def.is_icebreaker() {
            return self.worth_of_a_breaker(def);
        }
        self.scales().installing(def)
    }

    fn worth_of_a_breaker(&self, def: &CardDef) -> f32 {
        let mut rig = self.rig().filter(|def| def.is_icebreaker());
        let kinds = broken_kinds(def);
        let [kind] = kinds[..] else {
            // What breaks anything does it badly. It waits for a run that needs
            // it now.
            let has_one = rig.any(|other| broken_kinds(other).len() > 1);
            let stuck = self.stuck_at().is_some();
            return if stuck && !has_one && self.credits() >= 5 {
                3.0
            } else {
                0.0
            };
        };
        if rig.any(|other| broken_kinds(other) == [kind]) {
            return 0.0;
        }
        let ice = self.view.servers.iter().flat_map(|server| &server.ice);
        let met = ice.filter(|ice| reading::is_kind(self.view, ice, kind));
        3.0 + 2.0 * met.count().min(3) as f32
    }

    /// A trojan belongs on ice that nothing else can break.
    fn worth_of_a_trojan(&self, def: &CardDef, at: Destination) -> f32 {
        let Destination::On(id) = at else {
            return 0.0;
        };
        let hosted = self.view.rig.iter().any(|card| card.host == Some(id));
        let mut servers = self.view.servers.iter();
        let Some((server, ice)) = servers.find_map(|server| {
            let ice = server.ice.iter().find(|ice| ice.card.id == id)?;
            Some((server, ice))
        }) else {
            return 0.0;
        };
        if hosted || server.id == ServerId::Archives {
            return 0.0;
        }
        let unbreakable = self.stuck_at() == Some(id);
        if reading::makes_every_kind(def) {
            // It needs an icebreaker to go with it.
            let able = self.rig().any(|def| broken_kinds(def).len() == 1);
            return if unbreakable && able { 4.0 } else { 0.0 };
        }
        // One that breaks a kind of ice does so all over the server.
        if let [kind] = broken_kinds(def)[..] {
            let met = server.ice.iter();
            let met = met.filter(|ice| reading::is_kind(self.view, ice, kind));
            return 2.5 * met.count().min(2) as f32;
        }
        let remote = server.id.is_remote() && !server.root.is_empty();
        let strength = ice.strength.unwrap_or(2) as f32;
        1.0 + 0.3 * strength + if unbreakable { 1.5 } else { 0.0 } + if remote { 0.7 } else { 0.0 }
    }

    /// What it is worth to be rid of a Corp card, after paying to trash it.
    fn worth_of_trashing(&self, def: &CardDef, installed: Option<&InstalledView>) -> f32 {
        let (CardType::Asset { trash_cost } | CardType::Upgrade { trash_cost }) = def.card_type
        else {
            return 0.0;
        };
        // Credits that are only for this are as good as free.
        let trash_cost = trash_cost.saturating_sub(self.credits_for_trashing());
        if trash_cost > self.credits() {
            return 0.0;
        }
        (self.worth_of_being_rid_of(def, installed) - trash_cost as f32).max(0.0)
    }

    /// Credits on the Runner's cards that can only pay to trash things.
    fn credits_for_trashing(&self) -> u32 {
        let pays = |ability: &Ability| {
            matches!(
                ability,
                Ability::Always(Constant::PaysFor(Purpose::Trashing))
            )
        };
        let rig = self.view.rig.iter().filter(|installed| {
            let mut known = installed.card.known.into_iter();
            known.any(|card| card.def.abilities.iter().any(pays))
        });
        rig.map(|card| card.counters[Counter::Credit]).sum()
    }

    /// What it is worth to be rid of an asset or upgrade, however it is done.
    fn worth_of_being_rid_of(&self, def: &CardDef, installed: Option<&InstalledView>) -> f32 {
        let corp = Scales::new(self.view, Side::Corp);
        let rezzed = installed.is_some_and(|card| card.faceup);
        let cost = if rezzed { 0.0 } else { def.cost as f32 };
        // Even a card that seems to do nothing was put there for a reason.
        (corp.having(def, installed) - cost).max(2.0)
    }

    /// Pays to get in if what is inside is worth it.
    fn pay(&self) -> Option<Choice> {
        let asked = self.game.decision()?.asked_by?;
        let Effect::UnlessRunnerPays { effects, .. } = asked.effect else {
            return None;
        };
        let run = self.view.run.as_ref();
        let otherwise = match run.filter(|_| effects.contains(&Effect::EndRun)) {
            Some(run) => -self.worth_of_breaching(run.bound_for, 0),
            None => Scales::new(self.view, Side::Runner).effects(effects, asked.card.def, None),
        };
        self.best(|choice| match choice {
            // Suffering more than the grip holds is the end.
            Choice::Pay(Cost::Suffer(_, damage)) if damage as usize > self.grip() => f32::MIN,
            Choice::Pay(Cost::JackOut) => {
                run.map_or(0.0, |run| -self.worth_of_breaching(run.bound_for, 0) - 0.5)
            }
            Choice::Pay(cost) => -worth::price(cost),
            _ => otherwise,
        })
    }

    /// Takes the cards on the table first, and saves known traps for last.
    fn access(&self) -> Option<Choice> {
        let installed = self.view.servers.iter().flat_map(|server| &server.root);
        let installed: Vec<&InstalledView> = installed.collect();
        self.best(|choice| match choice {
            Choice::Access(Candidate::Card(id)) => {
                let card = installed.iter().find(|card| card.card.id == id);
                let trap = card
                    .and_then(|card| self.known(card))
                    .is_some_and(reading::is_trap);
                if trap { -1.0 } else { 1.0 }
            }
            // Out of Archives it can be used again.
            Choice::HostInstead { .. } => 0.5,
            _ => 0.0,
        })
    }

    fn trash_accessed(&self) -> Choice {
        let accessing = self.view.accessing;
        let Some(card) = accessing.and_then(|card| card.known) else {
            return Choice::Pass;
        };
        // An agenda is better stolen than trashed.
        if points(card.def).is_some() {
            return Choice::Pass;
        }
        let installed = self.view.servers.iter().flat_map(|server| &server.root);
        let installed = installed.clone().find(|i| i.card.id == card.id);
        let worth = self.worth_of_trashing(card.def, installed);
        let with = self
            .options
            .iter()
            .find(|choice| matches!(choice, Choice::TrashAccessedWith(_)));
        if let Some(with) = with {
            if self.is_used_up_by(*with) {
                let rid = match card.def.card_type {
                    CardType::Asset { .. } | CardType::Upgrade { .. } => {
                        self.worth_of_being_rid_of(card.def, installed)
                    }
                    _ if is_economy(card.def) => 3.0,
                    _ => 2.0,
                };
                // It is worth something to have it ready for the next one.
                return if rid >= 3.0 && rid - worth >= 2.0 {
                    *with
                } else if worth > 0.5 && self.options.contains(&Choice::TrashAccessed) {
                    Choice::TrashAccessed
                } else {
                    Choice::Pass
                };
            }
            // Two cards nobody will miss are cheaper than most credits.
            let trouble = card.def.is_ice() || worth > 0.0 || is_economy(card.def);
            let from_hand = |cost: &Cost| matches!(cost, Cost::TrashFromHand(_));
            let uses_cards = self.costs_of(*with).iter().any(from_hand);
            if trouble && (self.grip() >= 5 || !uses_cards) {
                return *with;
            }
        }
        if worth > 0.5 && self.options.contains(&Choice::TrashAccessed) {
            Choice::TrashAccessed
        } else {
            Choice::Pass
        }
    }

    /// Whether trashing the card being accessed with this trashes this too.
    fn is_used_up_by(&self, choice: Choice) -> bool {
        self.costs_of(choice).contains(&Cost::TrashThis)
    }

    /// What it costs to trash the card being accessed this way.
    fn costs_of(&self, choice: Choice) -> &'static [Cost] {
        let Choice::TrashAccessedWith(id) = choice else {
            return &[];
        };
        let mut rig = self.view.rig.iter().filter_map(|card| card.card.known);
        let card = rig.find(|card| card.id == id);
        let abilities = card.into_iter().flat_map(|card| &card.def.abilities);
        let mut costs = abilities.filter_map(|ability| match ability {
            Ability::TrashAccessed { costs, .. } => Some(costs.as_slice()),
            _ => None,
        });
        costs.next().unwrap_or_default()
    }

    /// Lets go of whatever is worth least, and only when it has to.
    fn make_room(&self) -> Option<Choice> {
        if self.options.contains(&Choice::Done) {
            return Some(Choice::Done);
        }
        self.best(|choice| {
            let Choice::Trash(id) = choice else {
                return f32::MIN;
            };
            let mut rig = self.view.rig.iter().filter_map(|card| card.card.known);
            let def = rig.find(|card| card.id == id).map(|card| card.def);
            match def {
                Some(def) if broken_kinds(def).len() == 1 => -3.0,
                Some(def) if def.is_icebreaker() => -2.0,
                _ => -1.0,
            }
        })
    }

    /// How much a card in the grip would be missed.
    fn worth_keeping(&self, card: Card) -> f32 {
        let def = card.def;
        let same = |other: &&Card| other.def.id == def.id && other.id != card.id;
        let copies = self.view.own.hand.iter().filter(same).count() as f32;
        let useless = def.unique && self.has(def);
        let spare = def.is_icebreaker()
            && self
                .rig()
                .any(|other| broken_kinds(other) == broken_kinds(def));
        let worth = match def.card_type {
            _ if useless || spare => 0.0,
            CardType::Program { .. } if def.is_icebreaker() => 5.0,
            _ if gains(def) >= 4.0 => 5.0,
            _ if is_economy(def) => 4.0,
            CardType::Event => 3.0,
            _ => 2.5,
        };
        worth - copies
    }
}

/// What to pay to carry on with the run, or whether to take what comes. Nothing
/// if there is no carrying on.
fn way_to_pay(view: &View, decision: &Decision) -> Option<Choice> {
    let affordable = decision.options.iter().filter_map(|choice| match choice {
        Choice::Pay(Cost::Suffer(_, damage)) if *damage as usize > view.own.hand.len() => None,
        Choice::Pay(Cost::JackOut) => None,
        Choice::Pay(cost) => Some((worth::price(*cost), *choice)),
        _ => None,
    });
    let asked = decision.asked_by.map(|asked| asked.effect);
    let Some(Effect::UnlessRunnerPays { effects, .. }) = asked else {
        return None;
    };
    let harm = if effects.contains(&Effect::EndRun) {
        f32::INFINITY
    } else {
        -Scales::new(view, Side::Runner).effects(effects, view.own.identity.def, None)
    };
    let least = affordable.min_by(|(a, _), (b, _)| a.total_cmp(b));
    match least {
        Some((price, pay)) if price <= harm => Some(pay),
        _ if harm.is_infinite() => None,
        _ => Some(Choice::Pass),
    }
}

/// Whether the Runner cannot spend credits on the subroutines of the ice they
/// are at.
fn is_frozen(view: &View) -> bool {
    let ice = view.ice_here().and_then(|ice| ice.card.known);
    let def = ice.map(|card| card.def);
    let freezes = |ability: &Ability| match ability {
        Ability::Always(Constant::FreezesCredits(condition)) => {
            reading::holds(view, condition) == Some(true)
        }
        _ => false,
    };
    def.is_some_and(|def| def.abilities.iter().any(freezes))
}

/// Whether what is installed this way is trashed again when the run ends.
fn is_soon_gone(install: &Install, def: &CardDef) -> bool {
    install.then.iter().any(|effect| match effect {
        Effect::IfIt(like, then) => {
            let trashes = |effect: &Effect| matches!(effect, Effect::AfterRun(after) if after.contains(&Effect::Trash(Which::It)));
            reading::fits(like, def) && then.iter().any(trashes)
        }
        _ => false,
    })
}

/// The credits an event is good for, after paying for it.
fn gains(def: &CardDef) -> f32 {
    let effects = def.abilities.iter().flat_map(|ability| match ability {
        Ability::Play(effects) => effects.as_slice(),
        _ => &[],
    });
    let credits = effects.map(|effect| match effect {
        Effect::GainCredits(amount) => amount.least() as f32,
        _ => 0.0,
    });
    credits.sum::<f32>() - def.cost as f32
}

/// What it takes to use this ability of a card, beyond the click.
fn cost_of_using(def: &CardDef, ability: usize) -> f32 {
    match def.abilities.get(ability) {
        Some(Ability::Action { costs, .. }) => costs.iter().map(|cost| worth::price(*cost)).sum(),
        _ => 0.0,
    }
}

/// The run a card starts when it is played, or when this ability is used, if it
/// starts one.
fn run_plan(card: &Card, ability: Option<usize>) -> Option<&'static RunPlan> {
    let effects = match ability {
        None => reading::played(card.def),
        Some(ability) => card
            .def
            .abilities
            .get(ability)
            .map_or(&[][..], Ability::effects),
    };
    let mut effects = effects.iter();
    effects.find_map(|effect| match effect {
        Effect::Run(plan) => Some(plan),
        _ => None,
    })
}

/// The kinds of ice an icebreaker works on.
fn broken_kinds(def: &CardDef) -> Vec<IceKind> {
    let effects = def.abilities.iter().flat_map(|ability| match ability {
        Ability::Paid { effects, .. } if def.is_icebreaker() => effects.as_slice(),
        _ => &[],
    });
    let mut kinds: Vec<IceKind> = def.abilities.iter().filter_map(reading::blunts).collect();
    for effect in effects {
        match effect {
            Effect::Break {
                kind: Some(kind), ..
            } => kinds.push(*kind),
            Effect::Break { kind: None, .. } => {
                kinds.extend([IceKind::Barrier, IceKind::CodeGate, IceKind::Sentry]);
            }
            _ => {}
        }
    }
    kinds
}

const fn points(def: &CardDef) -> Option<u32> {
    match def.card_type {
        CardType::Agenda { points, .. } => Some(points),
        _ => None,
    }
}

/// Whether a card is there to make money.
fn is_economy(def: &CardDef) -> bool {
    let pays = |effect: &Effect| match effect {
        Effect::GainCredits(_) | Effect::TakeCredits(_) => true,
        Effect::OneOf { options, .. } => options
            .iter()
            .any(|option| matches!(option.effects[..], [Effect::GainCredits(_)])),
        _ => false,
    };
    def.abilities.iter().any(|ability| match ability {
        Ability::Play(effects)
        | Ability::Action { effects, .. }
        | Ability::When { effects, .. } => effects.iter().any(pays),
        _ => false,
    }) && !def.is(Subtype::Trojan)
}

#[cfg(test)]
mod tests {
    use icebreach_engine::SeenCard;

    use super::*;
    use crate::decks::Matchup;

    fn card(game: &Game, side: Side) -> Card {
        game.view(side).own.hand[0]
    }

    fn accessed(card: Card, server: ServerId) -> Event {
        Event::Accessed {
            card: SeenCard::from(card),
            server,
            from_deck: server == ServerId::Rd,
        }
    }

    #[test]
    fn it_remembers_what_it_left_in_a_remote() {
        let (game, _) = Game::new(Matchup::STARTER.setup(1)).expect("the decks can be played");
        let card = card(&game, Side::Corp);
        let mut runner = Runner::default();
        runner.saw(&accessed(card, ServerId::Hq));
        assert!(runner.known.is_empty(), "cards in HQ are shuffled away");
        runner.saw(&accessed(card, ServerId::Remote(1)));
        assert_eq!(runner.known[&card.id].id, card.def.id);
    }

    #[test]
    fn a_card_it_left_on_rd_is_new_only_once() {
        let (game, _) = Game::new(Matchup::STARTER.setup(1)).expect("the decks can be played");
        let card = card(&game, Side::Corp);
        let mut runner = Runner::default();
        let worth = |runner: &Runner| {
            let thinking = Thinking {
                memory: runner,
                game: &game,
                view: &game.view(Side::Runner),
                options: &[],
            };
            thinking.worth_of_breaching(ServerId::Rd, 0)
        };
        assert!(worth(&runner) > 0.0);
        for _ in 0..2 {
            runner.saw(&Event::Breached {
                server: ServerId::Rd,
            });
            runner.saw(&accessed(card, ServerId::Rd));
        }
        assert_eq!(runner.seen_in_rd, 1, "it was the same card both times");
        assert!(worth(&runner) <= 0.0);
        runner.saw(&Event::Drew {
            side: Side::Corp,
            cards: Cards::Hidden(1),
        });
        assert!(worth(&runner) > 0.0);
    }
}
