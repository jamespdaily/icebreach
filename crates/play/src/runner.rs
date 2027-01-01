//! Plays the Runner well enough to practise against: builds a rig, watches its
//! money, and runs when what is inside is worth what it costs to get there.
//!
//! Everything is weighed in credits. A click spent on the basic action is worth
//! 1, so anything worth less than that is not done.

use std::collections::HashMap;

use icebreach_engine::ability::{
    Amount, Change, Constant, Count, Do, Duration, Filter, Forbidden, Install, Limit, Pick, Price,
    Purpose, Stat, Trigger, Which, Zone,
};
use icebreach_engine::{
    Ability, Candidate, Card, CardDef, CardType, Cards, Choice, Condition, Cost, Counter,
    DamageKind, Decision, DecisionKind, Deed, Destination, Effect, Event, Game, IceKind,
    InstalledView, ObjectId, RunPlan, ServerId, ServerView, Servers, Side, Span, Subtype, View,
};

use crate::plan::is_encounter;
use crate::reading;
use crate::scoreboard::Player;
use crate::tactics::{Tactic, bit, stealth_credits};
use crate::worth::{self, CARD, CLICK, PROGRAM, Scales, TAG};

/// What being stopped by ice costs beyond what is behind it.
const STOPPED: f32 = 6.0;
/// Agenda points on an average Corp card. Decks must hold about this many
/// [1.4.6a].
const POINTS_PER_CARD: f32 = 0.42;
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

/// What it takes to get to a server past the ice that is already rezzed.
struct Way {
    /// Everything spent and lost on the way.
    cost: f32,
    /// Credits left on arrival.
    credits: u32,
    /// Cards left in the grip on arrival.
    grip: usize,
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

    /// Rezzed ice that ends the run and that no installed icebreaker breaks.
    fn stuck_at(&self) -> Option<ObjectId> {
        let breaks = |ice: &InstalledView| {
            !ice.unbreakable
                && self.rig().any(|def| match broken_kinds(def)[..] {
                    [kind] => reading::is_kind(self.view, ice, kind),
                    _ => false,
                })
        };
        let mut ice = self.view.servers.iter().flat_map(|server| &server.ice);
        ice.find(|ice| ice.card.known.is_some() && !breaks(ice))
            .map(|ice| ice.card.id)
    }

    /// The run most worth making among everything that could start one, and
    /// what it is worth, if that is `more_than` this.
    fn best_run(&self, more_than: f32) -> Option<(Choice, f32)> {
        let mut best: Option<(Choice, f32)> = None;
        for choice in self.options {
            // What a card takes to use, beyond the click for the action.
            let mut price = 0.0;
            let plan = match choice {
                Choice::Run(_) => None,
                Choice::Play(id) => {
                    let card = self.at_hand().find(|card| card.id == *id);
                    let Some(plan) = card.as_ref().and_then(|card| run_plan(card, None)) else {
                        continue;
                    };
                    Some(plan)
                }
                Choice::Use { card: id, ability } => {
                    let mut rig = self.view.rig.iter().filter_map(|card| card.card.known);
                    let card = rig.find(|card| card.id == *id);
                    let runs = |card| run_plan(card, Some(*ability));
                    let Some(plan) = card.as_ref().and_then(runs) else {
                        continue;
                    };
                    price = card.map_or(0.0, |card| cost_of_using(card.def, *ability));
                    Some(plan)
                }
                _ => continue,
            };
            let least = |best: Option<(Choice, f32)>| best.map_or(more_than, |(_, most)| most);
            // Getting in is never better than free, so most runs need no more
            // thought.
            let servers = self.view.servers.iter().map(|server| server.id);
            let goals = servers.filter(|server| match choice {
                Choice::Run(id) => id == server,
                _ => true,
            });
            // Some cards take the Runner to another server in the end.
            let prize = |server: ServerId| self.prize(self.goal(server, plan), plan) - price;
            let goals = goals.map(|server| (server, prize(server)));
            let goals: Vec<_> = goals.filter(|(_, prize)| *prize > least(best)).collect();
            if goals.is_empty() {
                continue;
            }
            let mut start = self.game.clone();
            if start.choose(*choice).is_err() {
                continue;
            }
            let to_choose = start
                .decision()
                .is_some_and(|decision| decision.kind == DecisionKind::Server);
            for (server, prize) in goals {
                if prize <= least(best) {
                    continue;
                }
                let mut start = start.clone();
                if to_choose && start.choose(Choice::Run(server)).is_err() {
                    continue;
                }
                if start.running_on() != Some(server) {
                    continue;
                }
                let worth = self.worth_of_running(server, plan, start, prize);
                if let Some(worth) = worth.filter(|worth| *worth > least(best)) {
                    best = Some((*choice, worth));
                }
            }
        }
        best
    }

    /// Where a run on this server ends up, if a card can take the Runner to
    /// another.
    fn goal(&self, server: ServerId, plan: Option<&RunPlan>) -> ServerId {
        let instead = plan.into_iter().flat_map(|plan| &plan.if_successful);
        let mut instead = instead.filter_map(|effect| match effect {
            Effect::BreachInstead(other) => Some(*other),
            _ => None,
        });
        if let Some(other) = instead.next() {
            return other;
        }
        let Some(detour) = plan.and_then(|plan| plan.detour.as_ref()) else {
            return server;
        };
        let affordable = match detour.cost {
            None => true,
            Some(Cost::StealthCredits(credits)) => stealth_credits(self.view) >= credits,
            Some(_) => false,
        };
        let servers = self.view.servers.iter().map(|server| server.id);
        let reachable = servers.filter(|server| affordable && detour.to.include(*server));
        let inside = |server: &ServerId| self.worth_of_breaching(*server, 0);
        reachable
            .max_by(|a, b| inside(a).total_cmp(&inside(b)))
            .unwrap_or(server)
    }

    /// What a run would be worth if it cost nothing and nothing went wrong.
    fn prize(&self, server: ServerId, plan: Option<&RunPlan>) -> f32 {
        let mut lost = 0;
        let mut extra = 0.0;
        let effects = plan.into_iter().flat_map(|plan| {
            // What only happens to a run that fails is counted there.
            let afterwards = plan.afterwards.iter().flat_map(|effect| match effect {
                Effect::If {
                    condition:
                        Condition::Happened(Span::ThisRun, Deed::RanSuccessfully(Servers::Any)),
                    then,
                    ..
                } => &then[..],
                Effect::If {
                    condition: Condition::RanUnsuccessfully,
                    otherwise,
                    ..
                } => &otherwise[..],
                effect => std::slice::from_ref(effect),
            });
            let afterwards = afterwards.flat_map(Effect::all);
            plan.if_successful.iter().chain(afterwards)
        });
        for effect in effects {
            extra += match effect {
                Effect::TakeBadPublicity(_) => {
                    let effect = std::slice::from_ref(effect);
                    self.scales()
                        .effects(effect, self.view.own.identity.def, None)
                }
                Effect::TakeCredits(amount) => *amount as f32,
                Effect::Draw(cards) => cards.least() as f32 * CARD,
                Effect::LoseCredits(Side::Corp, amount) => {
                    lost = amount.least().min(self.view.opponent.credits);
                    lost as f32 * 0.8
                }
                Effect::GainCredits(Amount::Each(each, Count::CreditsJustLost)) => {
                    (each * lost) as f32
                }
                Effect::GainCredits(amount) => amount.least() as f32,
                Effect::GiveTags(tags) => -(tags.least() as f32 * TAG),
                Effect::Install(install) => self.best_install(install),
                // Nothing is accessed after all.
                Effect::InsteadOfBreach => -self.worth_of_breaching(server, more_accesses(plan)),
                Effect::Sabotage(_)
                | Effect::TrashRoot
                | Effect::OneOf { .. }
                | Effect::Pick(Pick {
                    then: Do::Access { .. },
                    ..
                }) => self.scales().effects(
                    std::slice::from_ref(effect),
                    self.view.own.identity.def,
                    None,
                ),
                _ => 0.0,
            };
        }
        // The card that starts the run could have been kept for later.
        let card = if self.is_playing_a_card(plan) {
            CARD
        } else {
            0.0
        };
        self.worth_of_breaching(server, more_accesses(plan)) + extra + self.worth_of_success(server)
            - card
    }

    /// What a run is worth that has got as far as `start`, or nothing if it
    /// should not be made at all.
    fn worth_of_running(
        &self,
        server: ServerId,
        plan: Option<&RunPlan>,
        start: Game,
        prize: f32,
    ) -> Option<f32> {
        let goal = self.goal(server, plan);
        let inside = self.worth_of_breaching(goal, more_accesses(plan));
        let during = plan.into_iter().flat_map(|plan| &plan.during);
        let dearer = during.filter(|change| change.stat == Stat::RezCost);
        let dearer = dearer.map(|change| change.by.least()).sum();
        let way = self.way_in(start, inside)?;
        let (mut through, trouble) = self.unknown_ice(self.server(server)?, &way, dearer)?;
        let guarded = !self.server(server)?.root.is_empty();
        if guarded && plan.is_some_and(|plan| plan.holds_out) {
            // The Corp has to pay to stop this one.
            through = f32::midpoint(through, 1.0);
        }
        if self.might_be_flatlined(goal, way.grip) {
            return None;
        }
        // Failing loses all of it, along with any card that was played.
        let lost = if self.is_playing_a_card(plan) {
            CARD
        } else {
            0.0
        };
        let lost = lost + self.price_of_failing(plan);
        // What it takes to start one, unless it already has.
        let to_start = match self.view.run {
            Some(_) => 0.0,
            None => {
                let cost = self.server(server)?.run_cost;
                cost.credits as f32 + cost.clicks as f32 * CLICK
            }
        };
        Some(through * (prize + lost) - lost - way.cost - trouble - to_start)
    }

    /// What the card that starts a run does to the Runner if it fails.
    fn price_of_failing(&self, plan: Option<&RunPlan>) -> f32 {
        let afterwards = plan.into_iter().flat_map(|plan| &plan.afterwards);
        let failing = afterwards.filter_map(|effect| match effect {
            Effect::If {
                condition: Condition::RanUnsuccessfully,
                then,
                ..
            } => Some(
                self.scales()
                    .effects(then, self.view.own.identity.def, None),
            ),
            _ => None,
        });
        -failing.sum::<f32>()
    }

    fn is_playing_a_card(&self, plan: Option<&RunPlan>) -> bool {
        plan.is_some_and(|plan| self.at_hand().any(|c| run_plan(&c, None) == Some(plan)))
    }

    /// What the Runner's own cards give for getting in at all.
    fn worth_of_success(&self, server: ServerId) -> f32 {
        let helps = |trigger: &Trigger| match trigger {
            Trigger::RunSucceeded(servers)
            | Trigger::RunEnded(servers)
            | Trigger::SuccessfulRunEnded(servers) => servers.include(server),
            _ => false,
        };
        let scales = self.scales();
        let cards = self.rig().chain([self.view.own.identity.def]);
        let mut worth: f32 = cards
            .flat_map(|def| def.abilities.iter().map(move |ability| (def, ability)))
            .filter_map(|(def, ability)| match ability {
                Ability::When {
                    triggers, effects, ..
                } if triggers.iter().any(helps) => Some(scales.effects(effects, def, None)),
                _ => None,
            })
            .sum();
        let waiting = self.view.own.hand.iter().any(|card| {
            let cheaper = |ability: &Ability| {
                matches!(
                    ability,
                    Ability::Always(Constant::Change(Change {
                        stat: Stat::InstallCost,
                        only_if: Some(Condition::Happened(
                            Span::ThisTurn,
                            Deed::RanSuccessfully(_)
                        )),
                        ..
                    }))
                )
            };
            card.def.abilities.iter().any(cheaper) && self.worth_of_a_breaker(card.def) > 0.0
        });
        if waiting && self.view.own.clicks > 1 {
            worth += 2.0;
        }
        worth
    }

    /// What the Runner can expect to find in a server.
    fn worth_of_breaching(&self, server: ServerId, extra: usize) -> f32 {
        let opponent = &self.view.opponent;
        match server {
            ServerId::Hq if opponent.hand_size == 0 => 0.0,
            ServerId::Hq => {
                let cards = (1 + extra + self.more_in(server)).min(opponent.hand_size) as f32;
                let hand = opponent.hand_size as f32;
                let unseen = (hand - self.memory.seen_in_hq as f32).max(0.0) / hand;
                cards * unseen * POINTS_PER_CARD * self.memory.habits.point
            }
            ServerId::Rd => {
                let cards = (1 + extra + self.more_in(server)).min(opponent.deck_size);
                let unseen = cards.saturating_sub(self.memory.seen_in_rd);
                unseen as f32 * POINTS_PER_CARD * self.memory.habits.point
            }
            ServerId::Archives => {
                let agendas = opponent.discard.iter().filter_map(|card| points(card.def));
                // The Corp seldom lets an agenda go there.
                let hidden = opponent.facedown_discards as f32 * 0.15;
                (agendas.sum::<u32>() as f32 + hidden) * self.memory.habits.point
            }
            ServerId::Remote(_) => self.server(server).map_or(0.0, |server| {
                let guarded = !server.ice.is_empty();
                let cards = server.root.iter();
                cards.map(|card| self.worth_in_remote(card, guarded)).sum()
            }),
        }
    }

    /// How many more cards the Runner's own cards let them access there.
    fn more_in(&self, server: ServerId) -> usize {
        let known = self.view.rig.iter().filter_map(|installed| {
            let known = installed.card.known?;
            Some((known.def, Some(installed)))
        });
        let cards = known.chain([(self.view.own.identity.def, None)]);
        let abilities = cards.flat_map(|(def, on)| def.abilities.iter().map(move |a| (a, on)));
        let abilities = abilities.filter_map(|(ability, on)| match ability {
            Ability::When {
                triggers,
                effects,
                limit,
                ..
            } if triggers.contains(&Trigger::Breached(server)) => {
                let used = *limit != Limit::None && self.memory.breached.contains(&server);
                (!used).then_some((effects, on))
            }
            _ => None,
        });
        let more = abilities.flat_map(|(effects, on)| {
            effects.iter().map(move |effect| match effect {
                Effect::Pay { costs, then } => {
                    let has = |cost: &Cost| match cost {
                        Cost::Counters(counter, amount) => {
                            on.is_some_and(|on| on.counters[*counter] >= *amount)
                        }
                        _ => false,
                    };
                    if costs.iter().all(has) {
                        accesses(then)
                    } else {
                        0
                    }
                }
                effect => accesses(std::slice::from_ref(effect)),
            })
        });
        more.sum()
    }

    fn worth_in_remote(&self, card: &InstalledView, guarded: bool) -> f32 {
        let urgent = if self.is_desperate() { 2.0 } else { 1.0 };
        let Some(def) = self.known(card) else {
            // Most Corps only advance or hide away what matters.
            let agenda = match (card.counters[Counter::Advancement], guarded) {
                (1.., _) => 0.75,
                (0, true) => 0.5,
                (0, false) => 0.2,
            };
            let agenda = (agenda * self.memory.habits.suspicion).min(1.0);
            return agenda * 2.1 * self.memory.habits.point * urgent + (1.0 - agenda) * 1.5;
        };
        if let Some(points) = points(def) {
            return points as f32 * self.memory.habits.point * urgent;
        }
        self.worth_of_trashing(def, Some(card))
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

    /// Whether a trap in there could do more damage than the Runner has cards.
    /// A Corp about to win has to be stopped all the same.
    fn might_be_flatlined(&self, server: ServerId, grip: usize) -> bool {
        let Some(server) = self.server(server).filter(|server| server.id.is_remote()) else {
            return false;
        };
        let damage = |card: &InstalledView| {
            let advanced = 2 + card.counters[Counter::Advancement] as usize;
            match self.known(card) {
                Some(def) => reading::trap(self.view, def, card) as usize,
                None if self.is_desperate() => 0,
                None => advanced,
            }
        };
        server.root.iter().any(|card| damage(card) > grip)
    }

    /// Plays a run on a copy of the game, up to the server itself, as if the
    /// Corp rezzes nothing more. Nothing that depends on chance or on hidden
    /// cards is looked at.
    fn way_in(&self, mut game: Game, inside: f32) -> Option<Way> {
        let mut at: Option<(ObjectId, Tactic)> = None;
        loop {
            let view = game.view(Side::Runner);
            let run = view.run.as_ref()?;
            let decision = game.decision()?;
            if decision.kind == DecisionKind::JackOut && run.ice_ahead == 0 {
                return Some(self.arrival(&view));
            }
            let next = match (decision.side, decision.kind) {
                (Side::Runner, DecisionKind::JackOut) => Choice::Continue,
                (Side::Runner, _) if is_encounter(&view, decision) => {
                    let ice = run.ice?;
                    let known = at.take().filter(|(id, _)| *id == ice);
                    let mut tactic = if let Some((_, tactic)) = known {
                        tactic
                    } else {
                        let (tactic, cost) = best_tactic(&view, inside)?;
                        if cost >= inside + STOPPED || leaves_it_to_chance(&view, &tactic) {
                            return None;
                        }
                        tactic
                    };
                    let next = tactic.next(&view, decision);
                    at = Some((ice, tactic));
                    next
                }
                (_, DecisionKind::Window) => Choice::Pass,
                // Something on the ice for the Corp to decide. Take the first.
                (Side::Corp, _) => decision.options[0],
                (Side::Runner, DecisionKind::Trigger) => {
                    let bypass = decision.options.contains(&Choice::Pass)
                        && run.encounter.is_some()
                        && !worth_bypassing(&view, inside);
                    if bypass {
                        Choice::Pass
                    } else {
                        decision.options[0]
                    }
                }
                // Only how many cards are left matters, not which.
                (Side::Runner, DecisionKind::Pay) => way_to_pay(&view, decision)?,
                (Side::Runner, _) => return None,
            };
            game.choose(next).ok()?;
        }
    }

    fn arrival(&self, view: &View) -> Way {
        let lost = |before: u32, after: u32| before.saturating_sub(after) as f32;
        let programs = |view: &View| view.rig.len() as f32;
        let virus = |view: &View| {
            let counters = view.rig.iter().map(|card| card.counters[Counter::Virus]);
            counters.sum::<u32>()
        };
        let in_action = self.view.run.is_none();
        // The first click is what every action costs.
        let clicks = lost(self.view.own.clicks, view.own.clicks) - f32::from(u8::from(in_action));
        let grip = self.grip().saturating_sub(view.own.hand.len()) as f32;
        // Only what trashes itself gets past this ice.
        let last_resort = self.stuck_at().is_some() && self.rig().any(reading::wears_out);
        Way {
            cost: self.credits() as f32 - view.own.credits as f32
                + clicks.max(0.0) * CLICK
                + grip * CARD
                + (programs(self.view) - programs(view)).max(0.0) * PROGRAM
                + lost(virus(self.view), virus(view)) * 0.7
                + (view.tags.saturating_sub(self.view.tags)) as f32 * TAG
                + if last_resort { 2.0 } else { 0.0 },
            credits: view.own.credits,
            grip: view.own.hand.len(),
        }
    }

    /// The chance of getting past the ice nobody has seen yet, and what it is
    /// likely to cost. Nothing if the Runner has too few cards to risk it.
    fn unknown_ice(&self, server: &ServerView, way: &Way, dearer: u32) -> Option<(f32, f32)> {
        let ahead = self
            .view
            .run
            .as_ref()
            .map_or(server.ice.len(), |run| run.ice_ahead);
        let hidden = server.ice.iter().take(ahead).filter(|ice| !ice.faceup);
        let hidden = i32::try_from(hidden.count()).unwrap_or(i32::MAX);
        let rezzes = match self.view.opponent.credits.saturating_sub(dearer) {
            0 => 0.0,
            1 | 2 => 0.3,
            3..=5 => 0.6,
            _ => 0.85_f32,
        };
        if hidden == 0 || rezzes == 0.0 {
            return Some((1.0, 0.0));
        }
        if way.grip < self.memory.habits.grip && !self.is_desperate() {
            return None;
        }
        let kinds = [IceKind::Barrier, IceKind::CodeGate, IceKind::Sentry];
        let breaks = |kind: &&IceKind| self.rig().any(|def| broken_kinds(def).contains(kind));
        let ready = kinds.iter().filter(breaks).count() as f32 / 3.0;
        let ready = ready * (way.credits as f32 / 5.0).min(1.0);
        let through = (1.0 - rezzes * 0.8 * (1.0 - ready)).powi(hidden);
        let each = rezzes * (3.0 * ready + 1.5);
        let fear = self.memory.habits.fear;
        // Making the Corp pay for its ice is worth something in itself.
        let trouble = hidden as f32 * (each * fear - rezzes * 1.5);
        Some((through.powf(fear), trouble))
    }

    /// Carries on for as long as the rest of the way is worth it.
    fn jack_out(&self) -> Choice {
        let Some(run) = &self.view.run else {
            return Choice::Continue;
        };
        if run.ice_ahead == 0 {
            return if self.might_be_flatlined(run.bound_for, self.grip()) {
                Choice::JackOut
            } else {
                Choice::Continue
            };
        }
        let inside = self.worth_of_breaching(run.bound_for, 0);
        let mut start = self.game.clone();
        let carries_on = start.choose(Choice::Continue).is_ok();
        let worth = || {
            let way = self.way_in(start, inside)?;
            let (through, trouble) = self.unknown_ice(self.server(run.server)?, &way, 0)?;
            Some(through * (inside + 1.0) - way.cost - trouble)
        };
        if carries_on && worth().is_some_and(|worth| worth > 0.0) {
            Choice::Continue
        } else {
            Choice::JackOut
        }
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

/// Whether the ice being encountered is trouble enough to use up a card that
/// gets past it.
fn worth_bypassing(view: &View, inside: f32) -> bool {
    best_tactic(view, inside).is_none_or(|(_, cost)| cost > 4.0)
}

/// The way to deal with the ice being encountered that costs least all told,
/// and what it costs. Being stopped costs whatever is `inside`.
fn best_tactic(view: &View, inside: f32) -> Option<(Tactic, f32)> {
    Tactic::lightest(view, |tactic| {
        let credits = view.funds.saturating_sub(tactic.credits);
        let clicks = view.own.clicks.saturating_sub(tactic.clicks);
        let left = unbroken(view, tactic);
        tactic.credits as f32
            + tactic.clicks as f32 * CLICK
            + tactic.counters as f32 * 0.7
            // Mayfly is gone once it has been used.
            + if tactic.trashes { 3.0 } else { 0.0 }
            + trouble(left, view, (credits, clicks), inside)
    })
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

/// The subroutines that would still fire.
fn unbroken<'a>(view: &'a View, tactic: &Tactic) -> impl Iterator<Item = &'a [Effect]> {
    let breaks = tactic.breaks;
    let run = view.run.as_ref();
    let encounter = run.and_then(|run| run.encounter.as_ref()).into_iter();
    let subroutines = encounter.flat_map(|it| it.subroutines.iter().copied().zip(&it.broken));
    let subroutines = subroutines.enumerate();
    subroutines
        .filter(move |(index, (_, broken))| !**broken && breaks & bit(*index) == 0)
        .map(|(_, (effects, _))| effects)
}

/// What it costs to let these subroutines fire.
fn trouble<'a>(
    subroutines: impl Iterator<Item = &'a [Effect]>,
    view: &View,
    (credits, clicks): (u32, u32),
    inside: f32,
) -> f32 {
    let mut harm = Harm {
        view,
        ice: view.ice_here(),
        inside,
        frozen: is_frozen(view),
        now: Standing {
            credits,
            clicks,
            corp: view.opponent.credits,
            damage: 0,
            tags: view.tags,
        },
    };
    let cost: f32 = subroutines
        .map(|effects| harm.all(effects, Side::Corp))
        .sum();
    let damage = harm.now.damage;
    match view.own.hand.len().checked_sub(damage) {
        None => 1_000.0,
        Some(0 | 1) if damage > 0 => cost + 3.0,
        Some(_) => cost,
    }
}

/// What subroutines do to the Runner as they fire one after another.
struct Harm<'a> {
    view: &'a View,
    ice: Option<&'a InstalledView>,
    /// What there is to gain from the run.
    inside: f32,
    /// Whether the Runner cannot spend credits.
    frozen: bool,
    now: Standing,
}

/// What both players have left partway through.
#[derive(Clone, Copy)]
struct Standing {
    credits: u32,
    clicks: u32,
    /// The Corp's credits.
    corp: u32,
    damage: usize,
    tags: u32,
}

impl Harm<'_> {
    fn stopped(&self) -> f32 {
        self.inside + STOPPED
    }

    fn all(&mut self, effects: &[Effect], by: Side) -> f32 {
        effects.iter().map(|effect| self.one(effect, by)).sum()
    }

    /// What some effects would cost, and how things would stand after them.
    fn would(&mut self, effects: &[Effect], by: Side) -> (f32, Standing) {
        let before = self.now;
        let cost = self.all(effects, by);
        (cost, std::mem::replace(&mut self.now, before))
    }

    fn amount(&self, amount: Amount) -> u32 {
        reading::amount(self.view, amount, self.ice)
    }

    /// What an effect costs the Runner. `by` is whoever it is about.
    fn one(&mut self, effect: &Effect, by: Side) -> f32 {
        match effect {
            Effect::EndRun => self.stopped(),
            // There is no stealing anything after this.
            Effect::Forbid(Duration::Run, Forbidden::StealingAndTrashing) => self.inside,
            Effect::UnlessRunnerPays { costs, effects } => self.unless_paid(costs, effects),
            Effect::As(side, effects) => self.all(effects, *side),
            Effect::Pay { then, .. } => self.all(then, by),
            Effect::If {
                condition,
                then,
                otherwise,
            } => match self.holds(condition) {
                Some(true) => self.all(then, by),
                Some(false) => self.all(otherwise, by),
                None => (self.would(then, by).0 + self.would(otherwise, by).0) / 2.0,
            },
            Effect::Trace { then, .. } => self.would(then, by).0 * worth::TRACED,
            Effect::OneOf { by, options, .. } => {
                let options: Vec<_> = options
                    .iter()
                    .map(|option| self.would(&option.effects, *by))
                    .collect();
                let options = options.into_iter();
                let picked = match by {
                    Side::Corp => options.max_by(|(a, _), (b, _)| a.total_cmp(b)),
                    Side::Runner => options.min_by(|(a, _), (b, _)| a.total_cmp(b)),
                };
                let Some((cost, after)) = picked else {
                    return 0.0;
                };
                self.now = after;
                cost
            }
            Effect::LoseClicks(clicks) => {
                let lost = self.now.clicks.min(*clicks);
                self.now.clicks -= lost;
                lost as f32 * CLICK
            }
            Effect::LoseCredits(Side::Runner, amount) => {
                let lost = self.now.credits.min(self.amount(*amount));
                self.now.credits -= lost;
                lost as f32
            }
            Effect::Damage(kind, amount) => {
                let amount = self.amount(*amount);
                self.now.damage += amount as usize;
                let each = match kind {
                    DamageKind::Net | DamageKind::Meat => CARD,
                    DamageKind::Core => 6.0,
                };
                amount as f32 * each
            }
            Effect::GiveTags(amount) => {
                let amount = self.amount(*amount);
                self.now.tags += amount;
                amount as f32 * TAG
            }
            Effect::GainCredits(amount) => {
                let amount = self.amount(*amount);
                match by {
                    Side::Corp => {
                        self.now.corp += amount;
                        amount as f32 * 0.7
                    }
                    Side::Runner => {
                        self.now.credits += amount;
                        -(amount as f32)
                    }
                }
            }
            effect if reading::installs_inward(effect) => 5.0,
            Effect::MayRez(..) | Effect::ResolveSubroutine(_) => 3.0,
            effect if reading::advances(effect) => 1.5,
            effect => reading::trashes_from_rig(effect).map_or(0.0, |like| self.trashed(like)),
        }
    }

    /// What it costs to have a card like this trashed, if there is one.
    fn trashed(&self, like: &Filter) -> f32 {
        match like {
            _ if !reading::in_rig(self.view, like) => 0.0,
            Filter::Resource => PROGRAM / 2.0,
            _ => PROGRAM,
        }
    }

    /// Pays the least it can if that is better than what happens otherwise.
    fn unless_paid(&mut self, costs: &[Cost], otherwise: &[Effect]) -> f32 {
        let (harm, after) = self.would(otherwise, Side::Corp);
        let grip = self.view.own.hand.len();
        let price = |cost: &Cost| match cost {
            Cost::Credits(price) if *price > self.now.credits || self.frozen => None,
            Cost::Clicks(clicks) if *clicks > self.now.clicks => None,
            Cost::Suffer(_, damage) if grip <= self.now.damage + *damage as usize => None,
            Cost::Suffer(_, damage) => Some(*damage as f32 * CARD),
            Cost::JackOut => Some(self.stopped()),
            cost => Some(worth::price(*cost)),
        };
        let prices = costs.iter().filter_map(|cost| Some((price(cost)?, *cost)));
        let least = prices.min_by(|(a, _), (b, _)| a.total_cmp(b));
        let Some((price, cost)) = least.filter(|(price, _)| *price < harm) else {
            self.now = after;
            return harm;
        };
        match cost {
            Cost::Credits(paid) => self.now.credits -= paid,
            Cost::Clicks(paid) => self.now.clicks -= paid,
            _ => {}
        }
        price
    }

    /// Whether something is true by now, if anyone can tell.
    fn holds(&self, condition: &Condition) -> Option<bool> {
        match condition {
            Condition::RunnerCreditsAtMost(most) => Some(self.now.credits <= *most),
            Condition::CorpCreditsAtLeast(least) => Some(self.now.corp >= *least),
            Condition::CorpRicher => Some(self.now.corp > self.now.credits),
            Condition::Tagged => Some(self.now.tags > 0),
            Condition::Untagged => Some(self.now.tags == 0),
            Condition::TagsAtLeast(least) => Some(self.now.tags >= *least),
            Condition::Counters(counter, least) => {
                self.ice.map(|ice| ice.counters[*counter] >= *least)
            }
            Condition::IsKind(kind) => self.ice.map(|ice| reading::is_kind(self.view, ice, *kind)),
            _ => reading::holds(self.view, condition),
        }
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

/// Whether what happens next cannot be known: the Corp picks, or it depends on
/// which card the damage hits.
fn leaves_it_to_chance(view: &View, tactic: &Tactic) -> bool {
    unbroken(view, tactic).any(|effects| {
        effects.iter().any(|effect| {
            matches!(
                effect,
                Effect::EndRun | Effect::OneOf { .. } | Effect::Trace { .. }
            ) || reading::ends_run_if(effect).is_some_and(|condition| match condition {
                Condition::DamageTrashedOddCost => true,
                Condition::Threat(_) | Condition::CorpRicher => {
                    reading::holds(view, condition) == Some(true)
                }
                _ => false,
            })
        })
    })
}

/// How many more cards a card lets the Runner access in the run it starts.
fn more_accesses(plan: Option<&RunPlan>) -> usize {
    plan.map_or(0, |plan| accesses(&plan.if_successful))
}

fn accesses(effects: &[Effect]) -> usize {
    let more = effects.iter().map(|effect| match effect {
        Effect::AccessMore(cards) => cards.least() as usize,
        _ => 0,
    });
    more.sum()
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
