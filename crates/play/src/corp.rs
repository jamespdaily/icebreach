//! Plays the Corp by simple rules: make money, put ice in front of what
//! matters, then score behind it. It decides from what the Corp can see and
//! never looks at the Runner's hand. A proper opponent comes later.

use icebreach_engine::ability::{Constant, Do, Trigger, Zone};
use icebreach_engine::{
    Ability, Card, CardDef, CardType, Choice, Counter, DecisionKind, Destination, Effect, Game,
    InstalledView, Instruction, ObjectId, ServerId, ServerView, Side, View,
};

use crate::reading;
use crate::scoreboard::Player;
use crate::worth::{Scales, price};

/// The Corp in this file, as a player for the scoreboard.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scripted;

impl Player for Scripted {
    fn answer(&mut self, game: &Game) -> Option<Choice> {
        answer(game)
    }
}

/// The Corp's answer, if it is the one being asked.
pub fn answer(game: &Game) -> Option<Choice> {
    let decision = game.decision().filter(|d| d.side == Side::Corp)?;
    let corp = Corp {
        view: game.view(Side::Corp),
        options: &decision.options,
        asked_by: decision.asked_by,
    };
    let choice = match decision.kind {
        DecisionKind::Mulligan => corp.mulligan(),
        DecisionKind::Action => corp.action(),
        DecisionKind::Window => corp.window(),
        DecisionKind::Discard | DecisionKind::TrashFromHand => corp.discard(),
        DecisionKind::Install => corp.install_for_free(),
        DecisionKind::Target => corp.target(),
        DecisionKind::MakeRoom => corp.offered(Choice::Done),
        DecisionKind::Trigger => corp.trigger(),
        DecisionKind::Option => corp.option(),
        DecisionKind::Search => corp.search(),
        DecisionKind::Play => corp.play(|corp, def| Some(corp.scales().playing(def))),
        DecisionKind::Forfeit => corp.forfeit(),
        DecisionKind::Pay => corp.pay(),
        _ => corp.first(|choice| choice != Choice::Pass),
    };
    choice.or_else(|| decision.options.first().copied())
}

/// Virus counters worth giving up a whole turn to be rid of.
const MANY_VIRUSES: u32 = 6;

struct Corp<'a> {
    view: View,
    options: &'a [Choice],
    asked_by: Option<Instruction>,
}

/// What the Corp uses a card in the root of a server for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    /// Points.
    Agenda,
    /// To look like an agenda, once it has this many advancement counters.
    Bluff(u32),
    /// To give something every turn.
    Income,
    /// To make the server beside it better.
    Guard,
    /// To get something out of an agenda scored beside it.
    Prize,
}

impl Use {
    fn of(def: &CardDef) -> Option<Self> {
        let set_off = |wanted: fn(&Trigger) -> bool| reading::triggers(def).any(wanted);
        match def.card_type {
            CardType::Agenda { .. } => Some(Self::Agenda),
            CardType::Asset { .. } if reading::is_trap(def) => Some(Self::Bluff(1)),
            // One that does more with more counters can take as many as an
            // agenda would.
            CardType::Asset { .. } if def.is_advanceable() => Some(Self::Bluff(4)),
            CardType::Asset { .. } => Some(Self::Income),
            CardType::Upgrade { .. } => {
                let scoring = |trigger: &Trigger| matches!(trigger, Trigger::Scored(_));
                Some(if set_off(scoring) {
                    Self::Prize
                } else {
                    Self::Guard
                })
            }
            _ => None,
        }
    }
}

impl Corp<'_> {
    fn first(&self, wanted: impl Fn(Choice) -> bool) -> Option<Choice> {
        self.options.iter().copied().find(|choice| wanted(*choice))
    }

    fn offered(&self, choice: Choice) -> Option<Choice> {
        self.first(|option| option == choice)
    }

    fn credits(&self) -> u32 {
        self.view.own.credits
    }

    fn installed(&self) -> impl Iterator<Item = &InstalledView> {
        let servers = self.view.servers.iter();
        servers.flat_map(|server| server.ice.iter().chain(&server.root))
    }

    fn def(&self, id: ObjectId) -> Option<&'static CardDef> {
        let installed = self.installed().filter_map(|card| card.card.known);
        let rig = self.view.rig.iter().filter_map(|card| card.card.known);
        let own = &self.view.own;
        let own = own.hand.iter().chain(&own.discard).chain(&own.searching);
        installed
            .chain(rig)
            .chain(own.copied())
            .find(|card| card.id == id)
            .map(|card| card.def)
    }

    fn server(&self, id: ServerId) -> Option<&ServerView> {
        self.view.servers.iter().find(|server| server.id == id)
    }

    fn mulligan(&self) -> Option<Choice> {
        let hand = &self.view.own.hand;
        let agendas = hand.iter().filter(|card| is_agenda(card.def)).count();
        let keep = agendas <= 2 && hand.iter().any(|card| card.def.is_ice());
        self.offered(if keep { Choice::Keep } else { Choice::Mulligan })
    }

    fn action(&self) -> Option<Choice> {
        self.finish_an_agenda()
            .or_else(|| self.punish())
            .or_else(|| self.purge())
            .or_else(|| self.play(|corp, def| corp.gains(def)))
            .or_else(|| self.first(|choice| matches!(choice, Choice::TrashResource(_))))
            .or_else(|| self.protect(1))
            .or_else(|| self.install_an_agenda())
            .or_else(|| self.advance())
            .or_else(|| self.install_an_asset())
            .or_else(|| self.reinforce())
            .or_else(|| self.play(|corp, def| corp.helps(def)))
            .or_else(|| self.draw())
            .or_else(|| self.first(|choice| matches!(choice, Choice::Use(_))))
            .or_else(|| self.advance_ice())
            .or_else(|| self.offered(Choice::GainCredit))
    }

    /// Hurts the Runner while it can.
    fn punish(&self) -> Option<Choice> {
        self.play(|corp, def| {
            let hurts = |effect: &Effect| {
                matches!(effect, Effect::Damage(..) | Effect::GiveTags(_))
                    || reading::trashes_from_rig(effect).is_some()
            };
            let hurts = reading::played(def).iter().flat_map(Effect::all).any(hurts);
            hurts.then(|| corp.scales().playing(def))
        })
    }

    fn purge(&self) -> Option<Choice> {
        let counters: u32 = self
            .view
            .rig
            .iter()
            .map(|card| card.counters[Counter::Virus])
            .sum();
        (counters >= MANY_VIRUSES).then(|| self.offered(Choice::Purge))?
    }

    /// Strengthens ice that gains from it. An identity may make the first
    /// counter on each piece pay for itself.
    fn advance_ice(&self) -> Option<Choice> {
        let mut triggers = reading::triggers(self.view.own.identity.def);
        let pays = triggers.any(|trigger| *trigger == Trigger::AdvancedUntouched);
        let mut ice = self.view.servers.iter().flat_map(|server| &server.ice);
        ice.find_map(|ice| {
            let wanted = match ice.counters[Counter::Advancement] {
                0 if pays => true,
                counters => counters < 3 && self.credits() >= 10,
            };
            wanted.then(|| self.offered(Choice::Advance(ice.card.id)))?
        })
    }

    const fn scales(&self) -> Scales<'_> {
        Scales::new(&self.view, Side::Corp)
    }

    /// Gives up the agenda that is worth least, counting what it pays for that.
    fn forfeit(&self) -> Option<Choice> {
        let loss = |choice: &Choice| {
            let Choice::Forfeit(id) = choice else {
                return f32::MAX;
            };
            let agendas = self.view.own.score_area.iter();
            let agenda = agendas.clone().find(|card| card.id == *id);
            agenda.map_or(f32::MAX, |card| {
                let pays = reading::set_off_by(card.def, &Trigger::Forfeited);
                let pays = pays.map(|effect| {
                    let effects = std::slice::from_ref(effect);
                    self.scales().effects(effects, card.def, None)
                });
                card.def.points() as f32 * 8.0 - pays.sum::<f32>()
            })
        };
        let options = self.options.iter().copied();
        options.min_by(|a, b| loss(a).total_cmp(&loss(b)))
    }

    /// Pays to end the run after all if what is in there matters more.
    fn pay(&self) -> Option<Choice> {
        self.first(
            |choice| matches!(choice, Choice::Pay(cost) if price(cost) < self.worth_of_ending_the_run()),
        )
        .or_else(|| self.offered(Choice::Pass))
    }

    /// Plays whichever operation is worth most, if any is worth anything.
    fn play(&self, worth: impl Fn(&Self, &CardDef) -> Option<f32>) -> Option<Choice> {
        let own = &self.view.own;
        let cards = own.hand.iter().chain(&own.discard);
        let offered = cards.filter(|card| self.offered(Choice::Play(card.id)).is_some());
        let worth = offered.filter_map(|card| Some((card.id, worth(self, card.def)?)));
        worth
            .filter(|(_, worth)| *worth > 0.0)
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(id, _)| Choice::Play(id))
    }

    /// What an operation that pays credits is worth.
    fn gains(&self, def: &CardDef) -> Option<f32> {
        let mut effects = reading::played(def).iter();
        let pays = effects.any(|effect| matches!(effect, Effect::GainCredits(_)));
        pays.then(|| self.scales().playing(def))
    }

    /// What any other operation is worth, if it is not one to keep for the
    /// right moment.
    fn helps(&self, def: &CardDef) -> Option<f32> {
        let waits = places_advancement(def).is_some();
        (!waits).then(|| self.scales().playing(def) - 1.0)
    }

    /// Installs the card in hand that is most worth having there, of those
    /// with one of these uses.
    fn install(&self, wanted: impl Fn(Use) -> bool, at: Destination) -> Option<Choice> {
        // One of each is enough in the root of a server.
        let there = |def: &CardDef| match at {
            Destination::Server(id) => self.server(id).is_some_and(|server| {
                let mut root = server.root.iter().filter_map(|card| card.card.known);
                root.any(|card| card.def.id == def.id)
            }),
            _ => false,
        };
        let hand = self.view.own.hand.iter().filter(|card| !there(card.def));
        let wanted = hand.filter(|card| Use::of(card.def).is_some_and(&wanted));
        let worth = |card: &Card| match card.def.card_type {
            // The most points for the least trouble.
            CardType::Agenda {
                requirement,
                points,
            } => points as f32 / requirement as f32,
            _ => self.scales().installing(card.def),
        };
        wanted
            .map(|card| (Choice::Install { card: card.id, at }, worth(card)))
            .filter(|(choice, _)| self.offered(*choice).is_some())
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(choice, _)| choice)
    }

    /// Unscored agendas in remotes, with how many counters each still needs.
    fn agendas(&self) -> impl Iterator<Item = (ObjectId, u32)> {
        self.installed().filter_map(|installed| {
            let CardType::Agenda { requirement, .. } = installed.card.known?.def.card_type else {
                return None;
            };
            let needs = requirement.saturating_sub(installed.counters[Counter::Advancement]);
            Some((installed.card.id, needs))
        })
    }

    /// Advances an agenda that can be scored before the turn is over.
    fn finish_an_agenda(&self) -> Option<Choice> {
        let clicks = self.view.own.clicks;
        // At the start of a turn everything was installed earlier, so a card
        // that places counters can reach it.
        let hand = self.view.own.hand.iter();
        let launch = hand.filter(|_| clicks == 3).find_map(|card| {
            let counters = places_advancement(card.def)?;
            Some((
                self.offered(Choice::Play(card.id))?,
                counters,
                card.def.cost,
            ))
        });
        self.agendas().find_map(|(id, needs)| {
            if let Some((launch, counters, cost)) = launch {
                // It takes a click, and so does each counter after those.
                let rest = needs.saturating_sub(counters);
                if needs >= counters && rest < clicks && self.credits() >= rest + cost {
                    return Some(launch);
                }
            }
            let possible = needs > 0 && needs <= clicks && needs <= self.credits();
            possible.then(|| self.offered(Choice::Advance(id)))?
        })
    }

    /// Puts ice on R&D and HQ until each has this many.
    fn protect(&self, ice: usize) -> Option<Choice> {
        let central = [ServerId::Rd, ServerId::Hq];
        central
            .into_iter()
            .filter(|id| self.server(*id).is_some_and(|s| s.ice.len() < ice))
            .find_map(|id| self.install_ice(Destination::Server(id), false))
    }

    fn install_ice(&self, at: Destination, remote: bool) -> Option<Choice> {
        // Ice that stops a run goes in front of a remote. The rest does more
        // good in front of HQ and R&D.
        let suits = |card: &&Card| reading::stops_runs(card.def) == remote;
        let ice = self.view.own.hand.iter().filter(|card| card.def.is_ice());
        let best = ice.clone().find(suits).or_else(|| ice.clone().next())?.id;
        self.offered(Choice::Install { card: best, at })
    }

    /// The remote to score in: the one with the most ice.
    fn scoring_remote(&self) -> Option<&ServerView> {
        let remotes = self.view.servers.iter().filter(|s| s.id.is_remote());
        remotes
            .filter(|server| !server.ice.is_empty())
            .max_by_key(|server| server.ice.len())
    }

    /// Whether that remote has no agenda or asset in it, or only one that the
    /// Corp would gladly replace with an agenda.
    fn has_space(&self, server: &ServerView, replacing: Option<Use>) -> bool {
        let mut root = server.root.iter().filter_map(|card| card.card.known);
        root.all(|card| {
            matches!(card.def.card_type, CardType::Upgrade { .. })
                || (replacing.is_some() && Use::of(card.def) == replacing)
        })
    }

    /// Installs an agenda, or something the Runner might take for one.
    fn install_an_agenda(&self) -> Option<Choice> {
        let agenda = |used| used == Use::Agenda;
        let Some(server) = self.scoring_remote() else {
            // No ice to spare, but money enough to rush it out in the open.
            let rich = self.credits() >= 15 && self.agendas().next().is_none();
            let in_the_open = || {
                let choice = self.install(agenda, Destination::NewRemote)?;
                let Choice::Install { card, at } = choice else {
                    return Some(choice);
                };
                // With no ice in the way, being seen to be dangerous is all the
                // protection there is.
                let faceup = self.offered(Choice::InstallFaceup { card, at });
                faceup.or(Some(choice))
            };
            return rich.then(in_the_open)?;
        };
        let at = Destination::Server(server.id);
        let ready = self.credits() >= 4 && self.has_space(server, Some(Use::Bluff(1)));
        let bluff = || {
            self.has_space(server, None)
                .then(|| self.install(|used| matches!(used, Use::Bluff(_)), at))?
        };
        ready.then(|| self.install(agenda, at))?.or_else(bluff)
    }

    /// Gets an agenda close enough to score next turn. Any further would only
    /// draw attention. A bluff gets enough counters to look the part.
    fn advance(&self) -> Option<Choice> {
        let agenda = self.agendas().find(|(_, needs)| *needs > 3);
        let bluff = || {
            let mut cards = self.installed();
            cards.find(|card| {
                let used = card.card.known.and_then(|known| Use::of(known.def));
                let counters = card.counters[Counter::Advancement];
                matches!(used, Some(Use::Bluff(most)) if counters < most)
            })
        };
        let target = agenda
            .map(|(id, _)| id)
            .or_else(|| bluff().map(|card| card.card.id))?;
        (self.credits() >= 5).then(|| self.offered(Choice::Advance(target)))?
    }

    fn install_an_asset(&self) -> Option<Choice> {
        let remotes = self.view.servers.iter().filter(|s| s.id.is_remote());
        if self.credits() < 2 || remotes.count() >= 4 {
            return None;
        }
        self.install(|used| used == Use::Income, Destination::NewRemote)
    }

    /// Builds somewhere to score, and thickens what is there.
    fn reinforce(&self) -> Option<Choice> {
        if self.credits() < 5 {
            return None;
        }
        let Some(remote) = self.scoring_remote() else {
            return self.install_ice(Destination::NewRemote, true);
        };
        let at = Destination::Server(remote.id);
        let thin = remote.ice.len() < 2;
        self.install(|used| matches!(used, Use::Guard | Use::Prize), at)
            .or_else(|| thin.then(|| self.install_ice(at, true))?)
            .or_else(|| self.protect(2))
    }

    fn draw(&self) -> Option<Choice> {
        let few = self.view.own.hand.len() < 4 && self.view.own.deck_size > 4;
        (few && self.credits() >= 5).then(|| self.offered(Choice::Draw))?
    }

    fn window(&self) -> Option<Choice> {
        let is_wise = |choice| match choice {
            Choice::Rez(id) => self.should_rez(id),
            Choice::RezWith { card, cost } => {
                self.should_rez(card) && price(cost) < self.worth_of_rezzing(card)
            }
            _ => false,
        };
        // What gains from an agenda has to be face up before it is scored.
        self.first(|choice| matches!(choice, Choice::Rez(id) if self.is_about_to_gain(id)))
            .or_else(|| self.first(|choice| matches!(choice, Choice::Score(_))))
            .or_else(|| self.first(is_wise))
            .or_else(|| self.first(|choice| matches!(choice, Choice::UsePaid { card, .. } if self.saves_agendas(card))))
            .or_else(|| self.offered(Choice::Pass))
    }

    /// What it is worth to have a card face up now, before anything it costs.
    fn worth_of_rezzing(&self, id: ObjectId) -> f32 {
        match self.def(id) {
            Some(def) if def.is_ice() => self.worth_of_ending_the_run(),
            Some(def) => self.scales().having(def, None),
            None => 0.0,
        }
    }

    /// Whether this can put agendas in Archives back into R&D, and there are
    /// some for the Runner to find there.
    fn saves_agendas(&self, id: ObjectId) -> bool {
        let shuffles = |effect: &Effect| {
            matches!(effect, Effect::Pick(pick)
                if pick.from[..] == [Zone::Discard] && pick.then == Do::ShuffleIntoDeck)
        };
        let paid = |ability: &Ability| matches!(ability, Ability::Paid { effects, .. } if effects.iter().any(shuffles));
        let able = self
            .def(id)
            .is_some_and(|def| def.abilities.iter().any(paid));
        able && self.view.own.discard.iter().any(|card| is_agenda(card.def))
    }

    /// Installs what a card allows: ice in front of whatever has least, or
    /// something that pays. An agenda is not put where the Runner is running.
    fn install_for_free(&self) -> Option<Choice> {
        let ice = |choice: &Choice| match choice {
            Choice::Install {
                card,
                at: Destination::Server(server),
            } => {
                let is_ice = self.def(*card).is_some_and(CardDef::is_ice);
                let ahead = self.server(*server).map(|server| server.ice.len());
                ahead.filter(|_| is_ice && *server != ServerId::Archives)
            }
            _ => None,
        };
        let thinnest = self.options.iter().filter(|choice| ice(choice).is_some());
        let thinnest = thinnest.min_by_key(|choice| ice(choice)).copied();
        thinnest
            .or_else(|| self.install(|used| used == Use::Income, Destination::NewRemote))
            .or_else(|| self.offered(Choice::Pass))
    }

    fn has_use(&self, id: ObjectId, used: Use) -> bool {
        self.def(id).and_then(Use::of) == Some(used)
    }

    /// Whether this gains from an agenda beside it that can be scored now.
    fn is_about_to_gain(&self, id: ObjectId) -> bool {
        let mut servers = self.view.servers.iter();
        let beside = servers.find(|server| holds(server, id));
        self.has_use(id, Use::Prize)
            && beside.is_some_and(|server| {
                let mut root = server.root.iter();
                root.any(|card| self.offered(Choice::Score(card.card.id)).is_some())
            })
    }

    /// Whether a card that trashes itself to do damage would do enough.
    fn hits_hard(&self, id: ObjectId) -> bool {
        let installed = self.installed().find(|installed| installed.card.id == id);
        let damage = installed.map_or(0, |installed| self.damage_at_turn_start(installed));
        damage >= 3 || damage as usize > self.view.opponent.hand_size
    }

    fn damage_at_turn_start(&self, installed: &InstalledView) -> u32 {
        let Some(card) = installed.card.known else {
            return 0;
        };
        let effects = reading::set_off_by(card.def, &Trigger::TurnBegan).flat_map(Effect::all);
        let damage = effects.map(|effect| match effect {
            Effect::Damage(_, amount) => reading::amount(&self.view, *amount, Some(installed)),
            _ => 0,
        });
        damage.sum()
    }

    /// Whether this waits for the start of a turn to do damage.
    fn is_a_bomb(&self, id: ObjectId) -> bool {
        self.def(id).is_some_and(|def| {
            let mut effects = reading::set_off_by(def, &Trigger::TurnBegan).flat_map(Effect::all);
            effects.any(|effect| matches!(effect, Effect::Damage(..)))
        })
    }

    fn should_rez(&self, id: ObjectId) -> bool {
        let Some(def) = self.def(id) else {
            return false;
        };
        let server = |id| self.view.servers.iter().find(|s| holds(s, id));
        match (def.card_type, &self.view.run) {
            (CardType::Ice { .. }, Some(run)) => match self.server(run.server) {
                Some(server) if server.id.is_remote() => !server.root.is_empty(),
                Some(server) if server.id == ServerId::Archives => {
                    self.view.own.discard.iter().any(|card| is_agenda(card.def))
                }
                _ => true,
            },
            // What refills every turn cannot start too soon.
            (CardType::Upgrade { .. }, None) if refills(def) => self.view.active == Side::Corp,
            // Its last chance is after the Runner decides not to jack out.
            (CardType::Upgrade { .. }, Some(run)) if Use::of(def) == Some(Use::Guard) => {
                let here = server(id).is_some_and(|server| server.id == run.server);
                here && run.ice.is_none() && run.ice_ahead == 0
            }
            (CardType::Asset { .. }, None) if self.view.active == Side::Corp => {
                // The Corp's turn has a window before it formally begins
                // [5.6.1b]. Rezzed there, a card that waits for that pays at
                // once and warns the Runner of nothing. Any later and it waits
                // a turn.
                let first = self.view.own.clicks == 3;
                let waits = reading::set_off_by(def, &Trigger::TurnBegan)
                    .next()
                    .is_some();
                let does_something = self.scales().having(def, None) > 0.0;
                if self.is_a_bomb(id) {
                    first && self.hits_hard(id)
                } else if waits {
                    first
                } else {
                    does_something && !reading::is_trap(def)
                }
            }
            _ => false,
        }
    }

    /// Uses everything it may, but waits with damage until it hurts.
    fn trigger(&self) -> Option<Choice> {
        self.first(|choice| match choice {
            Choice::Trigger(id) => {
                (!self.is_a_bomb(id) || self.hits_hard(id)) && self.is_worth_its_cost(id)
            }
            _ => false,
        })
        .or_else(|| self.offered(Choice::Pass))
    }

    /// Whether a card that charges for ending a run is asked to when it
    /// matters enough.
    fn is_worth_its_cost(&self, id: ObjectId) -> bool {
        let Some(def) = self.def(id) else {
            return true;
        };
        let approached = &Trigger::ServerApproached;
        reading::set_off_by(def, approached).all(|effect| match effect {
            Effect::Pay { costs, then } if then.contains(&Effect::EndRun) => {
                let price: f32 = costs.iter().map(|cost| price(*cost)).sum();
                self.worth_of_ending_the_run() > price
            }
            _ => true,
        })
    }

    /// Picks what is best for the Corp out of what a card offers.
    fn option(&self) -> Option<Choice> {
        let Some(Instruction {
            card,
            effect: Effect::OneOf { options, .. },
        }) = self.asked_by
        else {
            return None;
        };
        let worth = |choice: &Choice| {
            let Choice::Option(index) = choice else {
                return f32::MIN;
            };
            let effects = &options[*index].effects;
            if effects.contains(&Effect::EndRun) {
                return self.worth_of_ending_the_run();
            }
            let worth = Scales::new(&self.view, card.def.side).effects(effects, card.def, None);
            match card.def.side {
                Side::Corp => worth,
                Side::Runner => -worth,
            }
        };
        let options = self.options.iter().copied();
        options.max_by(|a, b| worth(a).total_cmp(&worth(b)))
    }

    /// Keeping the Runner from an agenda matters more than any program.
    fn worth_of_ending_the_run(&self) -> f32 {
        let run = self.view.run.as_ref();
        let server = run.and_then(|run| self.server(run.server));
        let agenda = server.is_some_and(|server| {
            let mut root = server.root.iter().filter_map(|card| card.card.known);
            root.any(|card| is_agenda(card.def))
        });
        if agenda { 20.0 } else { 0.5 }
    }

    /// Finds money, if it can be used, or something to score with, or the most
    /// expensive thing.
    fn search(&self) -> Option<Choice> {
        let worth = |choice: &Choice| {
            let Choice::Target(id) = choice else {
                return 0.0;
            };
            let Some(def) = self.def(*id).filter(|def| def.cost <= self.credits()) else {
                return 0.0;
            };
            let places = places_advancement(def).map_or(0.0, |counters| counters as f32 * 2.0);
            self.gains(def).unwrap_or(places)
        };
        let best = self.options.iter().copied();
        let best = best.max_by(|a, b| worth(a).total_cmp(&worth(b)));
        best.filter(|best| worth(best) > 0.0)
            .or_else(|| self.target())
    }

    /// Discards what it can best do without. Agendas go last: Archives is the
    /// easiest place to steal from.
    fn discard(&self) -> Option<Choice> {
        let keep = |choice: &Choice| {
            let (Choice::Discard(id) | Choice::Target(id)) = choice else {
                return 0;
            };
            match self.def(*id).map(|def| def.card_type) {
                Some(CardType::Agenda { .. }) => 4,
                Some(CardType::Ice { .. }) => 3,
                Some(CardType::Operation { .. }) => 2,
                _ => 1,
            }
        };
        self.options.iter().copied().min_by_key(keep)
    }

    /// What it can best do without, if that is what it is asked for, and no
    /// more than it must. Otherwise an agenda if there is one, or whatever is
    /// worth most.
    fn target(&self) -> Option<Choice> {
        let asked = self.asked_by.map(|asked| asked.effect);
        let trashes = matches!(asked, Some(Effect::Pick(pick))
            if pick.from[..] == [Zone::Hand]
                && matches!(pick.then, Do::Trash | Do::ShuffleIntoDeck))
            || matches!(asked, Some(Effect::Sabotage(_)));
        if trashes {
            return self.offered(Choice::Done).or_else(|| self.discard());
        }
        let worth = |choice: &Choice| match choice {
            Choice::Target(id) => self
                .def(*id)
                .map(|def| (true, is_agenda(def), def.cost))
                .unwrap_or_default(),
            _ => Default::default(),
        };
        self.options.iter().copied().max_by_key(worth)
    }
}

/// How many advancement counters an operation places on a card.
fn places_advancement(def: &CardDef) -> Option<u32> {
    reading::played(def).iter().find_map(|effect| match effect {
        Effect::Pick(pick) => match pick.then {
            Do::Place(Counter::Advancement, counters) => Some(counters),
            _ => None,
        },
        _ => None,
    })
}

fn refills(def: &CardDef) -> bool {
    let recurring = |a: &Ability| matches!(a, Ability::Always(Constant::Recurring(_)));
    def.abilities.iter().any(recurring)
}

const fn is_agenda(def: &CardDef) -> bool {
    matches!(def.card_type, CardType::Agenda { .. })
}

fn holds(server: &ServerView, id: ObjectId) -> bool {
    let mut cards = server.ice.iter().chain(&server.root);
    cards.any(|card| card.card.id == id)
}
