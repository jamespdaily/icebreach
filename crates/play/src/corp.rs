//! Plays the Corp by simple rules: make money, put ice in front of what
//! matters, then score behind it. It decides from what the Corp can see and
//! never looks at the Runner's hand. A proper opponent comes later.

use std::cmp::Reverse;

use icebreach_engine::ability::{
    Agendas, Amount, Constant, Count, Do, Filter, Stat, Trigger, Where, Zone,
};
use icebreach_engine::{
    Ability, Card, CardDef, CardType, Choice, Cost, Counter, DecisionKind, Destination, Effect,
    Game, InstalledView, Instruction, ObjectId, ServerId, ServerView, Side, View,
};

use crate::reading;
use crate::scoreboard::Player;
use crate::worth::{Scales, TAG, price};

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
        DecisionKind::Rez => corp.rez_for_less(),
        DecisionKind::Subroutine => corp.subroutine(),
        DecisionKind::Tags => corp.tags(),
        DecisionKind::Bid => {
            let most = u32::try_from(decision.options.len()).map_or(0, |bids| bids - 1);
            corp.offered(Choice::Bid(reading::whim(&corp.view, most)))
        }
        DecisionKind::PayAsMany => decision.options.last().copied(),
        DecisionKind::Name => corp.name(),
        // As much as it takes to be sure of it, or nothing.
        DecisionKind::Trace { own, other } => {
            let sure = (other + corp.view.funds + 1).saturating_sub(own);
            let bid = corp.offered(Choice::Bid(sure));
            bid.or_else(|| corp.offered(Choice::Bid(0)))
        }
        // Damage that would win the game is not for holding back.
        DecisionKind::PreventDamage(_, damage)
            if damage as usize > corp.view.opponent.hand_size =>
        {
            corp.offered(Choice::Pass)
        }
        _ => corp.first(|choice| choice != Choice::Pass),
    };
    choice.or_else(|| decision.options.first().copied())
}

/// Virus counters worth giving up a card to be rid of.
const SOME_VIRUSES: u32 = 2;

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
            CardType::Asset { .. } if reading::is_trap(def) => {
                Some(Self::Bluff(u32::from(def.is_advanceable())))
            }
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
        // The Runner's agendas are the Corp's cards too.
        let agendas = self.view.own.score_area.iter();
        let agendas = agendas.chain(&self.view.opponent.score_area);
        let own = own.chain(agendas).chain(&self.view.revealed);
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
        self.score_an_operation()
            .or_else(|| self.finish_an_agenda())
            .or_else(|| self.rush())
            .or_else(|| self.punish())
            .or_else(|| self.purge())
            .or_else(|| self.use_up())
            .or_else(|| self.play(|corp, def| corp.gains(def)))
            .or_else(|| self.first(|choice| matches!(choice, Choice::TrashResource(_))))
            .or_else(|| self.use_against_the_runner())
            .or_else(|| self.protect(1))
            .or_else(|| self.install_an_agenda())
            .or_else(|| self.advance())
            .or_else(|| self.install_an_asset())
            .or_else(|| self.reinforce())
            .or_else(|| self.play(|corp, def| corp.helps(def)))
            .or_else(|| self.draw())
            .or_else(|| {
                self.first(|choice| {
                    matches!(choice, Choice::Use { card: id, .. }
                        if self.has_room_for(id) && !self.only_moves(id) && self.is_ripe(id))
                })
            })
            .or_else(|| self.advance_ice())
            .or_else(|| self.offered(Choice::GainCredit))
    }

    /// Plays an operation that is worth points itself.
    fn score_an_operation(&self) -> Option<Choice> {
        self.play(|corp, def| scores(def).then(|| corp.scales().playing(def)))
    }

    /// The action on one of the Corp's cards: what it takes and what it does.
    fn use_of(&self, id: ObjectId) -> Option<(&'static [Cost], &'static [Effect])> {
        let identity = Some(self.view.own.identity).filter(|card| card.id == id);
        let def = identity.map(|card| card.def).or_else(|| self.def(id))?;
        def.abilities.iter().find_map(|ability| match ability {
            Ability::Action { costs, effects, .. } => Some((&costs[..], &effects[..])),
            _ => None,
        })
    }

    /// Whether what a card draws can be kept, and R&D can spare it.
    fn has_room_for(&self, id: ObjectId) -> bool {
        let effects = self.use_of(id).map_or(&[][..], |(_, effects)| effects);
        let drawn = effects.iter().map(|effect| match effect {
            Effect::Draw(cards) => cards.least() as usize,
            _ => 0,
        });
        let drawn: usize = drawn.sum();
        let own = &self.view.own;
        drawn == 0 || (own.hand.len() <= 3 && own.deck_size > drawn + 6)
    }

    /// Uses what a card on the Runner's side lets the Corp do, whether it is one
    /// of their own or an agenda they stole.
    fn use_against_the_runner(&self) -> Option<Choice> {
        let theirs = |id| {
            let mut rig = self.view.rig.iter();
            let mut stolen = self.view.opponent.score_area.iter();
            rig.any(|card| card.card.id == id) || stolen.any(|card| card.id == id)
        };
        self.first(|choice| matches!(choice, Choice::Use { card, .. } if theirs(card)))
    }

    /// Whether all an action does is change where ice is, which has no end.
    fn only_moves(&self, id: ObjectId) -> bool {
        let effects = self.use_of(id).map_or(&[][..], |(_, effects)| effects);
        let moves = |effect: &Effect| matches!(effect, Effect::Pick(pick) if matches!(pick.then, Do::Swap | Do::SwapWith(_)));
        !effects.is_empty() && effects.iter().all(moves)
    }

    /// Whether now is a good time for an action that is a waste at any other.
    fn is_ripe(&self, id: ObjectId) -> bool {
        let Some((costs, effects)) = self.use_of(id) else {
            return true;
        };
        let own = &self.view.own;
        let agendas = |cards: &[Card]| cards.iter().filter(|card| is_agenda(card.def)).count();
        let installed = self.installed().find(|card| card.card.id == id);
        let credits = installed.map_or(0, |card| card.counters[Counter::Credit]);
        effects
            .iter()
            .flat_map(Effect::all)
            .all(|effect| match effect {
                // It waits for an agenda to score with them.
                Effect::GainClicks(_) => !costs.contains(&Cost::TrashThis),
                Effect::Damage(_, damage) if costs.contains(&Cost::TrashThis) => {
                    let damage = reading::amount(&self.view, *damage, installed);
                    damage >= 3 || damage as usize > self.view.opponent.hand_size
                }
                // It takes them all, and then has to be installed again.
                Effect::TakeCredits(u32::MAX) => credits >= 6,
                Effect::Pick(pick)
                    if pick.then == Do::ShuffleIntoDeck && pick.like == Filter::Agenda =>
                {
                    agendas(&own.discard) > 0 || agendas(&own.hand) > 2
                }
                Effect::Pick(pick) if pick.from.contains(&Zone::RootHere) => {
                    let server = self.view.servers.iter().find(|server| holds(server, id));
                    let mut agendas = self.agendas();
                    server.is_some_and(|server| {
                        agendas.any(|(id, needs)| needs > 0 && holds(server, id))
                    })
                }
                Effect::Install(install)
                    if install.then.contains(&Effect::RezIt)
                        && costs.contains(&Cost::RevealAndTrashThis) =>
                {
                    own.hand.iter().any(|card| {
                        card.id != id
                            && card.def.cost >= 5
                            && (card.def.is_ice() || Use::of(card.def).is_some())
                    })
                }
                // Only ice that is worth advancing gains from it, and this is
                // ice itself.
                Effect::Pick(pick)
                    if costs.contains(&Cost::RevealAndTrashThis)
                        && matches!(pick.then, Do::Place(Counter::Advancement, _)) =>
                {
                    let Do::Place(_, counters) = pick.then else {
                        return false;
                    };
                    let mut agendas = self.agendas().filter(|(agenda, _)| {
                        let def = self.def(*agenda);
                        def.is_some_and(|def| reading::fits(&pick.like, def))
                    });
                    agendas.any(|(_, needs)| needs > 0 && needs <= counters.least())
                }
                // It is worth more as a threat, until it wins the game.
                Effect::Damage(_, damage) if costs.contains(&Cost::RevealAndTrashThis) => {
                    damage.least() as usize > self.view.opponent.hand_size
                }
                _ => true,
            })
    }

    /// Uses a card that takes most of a turn, as long as there is that much
    /// left and the hand has room for what it gives.
    fn use_up(&self) -> Option<Choice> {
        self.first(|choice| {
            let Choice::Use { card: id, .. } = choice else {
                return false;
            };
            let long = |cost: &Cost| matches!(cost, Cost::Clicks(_));
            let costs = self.use_of(id).map_or(&[][..], |(costs, _)| costs);
            costs.iter().any(long) && self.has_room_for(id) && self.is_ripe(id)
        })
    }

    /// Installs an agenda that a card with more clicks lets it score at once.
    fn rush(&self) -> Option<Choice> {
        // Some cards make the Corp pay for being in a hurry.
        let burden = |a: &Ability| matches!(a, Ability::Always(Constant::BurdensHaste));
        let mut rig = self.view.rig.iter().filter_map(|card| card.card.known);
        if rig.any(|card| card.def.abilities.iter().any(burden)) {
            return None;
        }
        let clicks = self.view.own.clicks;
        let (_, more, cost) = self.more_clicks()?;
        // Installing the agenda and playing the card take a click each.
        let left = (clicks + more).checked_sub(2)?;
        let own = &self.view.own;
        let ready = own.hand.iter().filter(|card| match card.def.card_type {
            CardType::Agenda { requirement, .. } => {
                requirement <= left && requirement + cost <= self.credits()
            }
            _ => false,
        });
        let agenda = ready.max_by_key(|card| card.def.points())?.id;
        let empty = self.scoring_remote().filter(|s| self.has_space(s, None));
        let at = empty.map_or(Destination::NewRemote, |s| Destination::Server(s.id));
        self.offered(Choice::Install { card: agenda, at })
    }

    /// An operation in hand that gives clicks: the choice to play it, how many
    /// it gives and what it costs.
    fn more_clicks(&self) -> Option<(Choice, u32, u32)> {
        let installed = self.options.iter().find_map(|choice| {
            let Choice::Use { card, .. } = choice else {
                return None;
            };
            Some((*choice, gives_clicks_once(self.def(*card)?)?, 0))
        });
        let mut hand = self.view.own.hand.iter();
        let in_hand = hand.find_map(|card| {
            let mut effects = reading::played(card.def).iter();
            let clicks = effects.find_map(|effect| match effect {
                Effect::GainClicks(clicks) => Some(*clicks),
                _ => None,
            })?;
            let play = self.offered(Choice::Play(card.id))?;
            Some((play, clicks, card.def.cost))
        });
        installed.or(in_hand)
    }

    /// Rezzes the dearest card it can while it costs less.
    fn rez_for_less(&self) -> Option<Choice> {
        let cost = |choice: &Choice| match choice {
            Choice::Rez(id) => self.def(*id).map(|def| def.cost),
            _ => None,
        };
        let dearest = self.options.iter().copied().max_by_key(cost);
        dearest
            .filter(|choice| cost(choice).is_some())
            .or_else(|| self.offered(Choice::Pass))
    }

    /// Resolves whichever subroutine does most. One that only resolves another
    /// comes last, so that two such pieces of ice do not go round for ever.
    fn subroutine(&self) -> Option<Choice> {
        let worth = |choice: &Choice| {
            let Choice::Resolve { card, subroutine } = choice else {
                return f32::MIN;
            };
            let Some(def) = self.def(*card) else {
                return f32::MIN;
            };
            let effects = def.subroutines().nth(*subroutine).unwrap_or_default();
            match effects {
                [Effect::ResolveSubroutine(_)] => -1.0,
                effects if effects.contains(&Effect::EndRun) => self.worth_of_ending_the_run(),
                effects => self.scales().effects(effects, def, None),
            }
        };
        let options = self.options.iter().copied();
        options.max_by(|a, b| worth(a).total_cmp(&worth(b)))
    }

    /// Removes the number of tags that pays best. To play a card that takes back
    /// an agenda, that is as many as it can.
    fn tags(&self) -> Option<Choice> {
        let drains = matches!(
            self.asked_by.map(|asked| asked.effect),
            Some(Effect::RemoveAnyTags)
        );
        let worth = |choice: &Choice| match choice {
            Choice::RemoveTags(tags) if drains => {
                let lost = (tags * 5).min(self.view.opponent.credits);
                lost as f32 * 1.8 - *tags as f32 * TAG
            }
            Choice::RemoveTags(tags) => *tags as f32,
            _ => f32::MIN,
        };
        let options = self.options.iter().copied();
        options.max_by(|a, b| worth(a).total_cmp(&worth(b)))
    }

    /// Hurts the Runner while it can.
    fn punish(&self) -> Option<Choice> {
        self.play(|corp, def| {
            let hurts = |effect: &Effect| {
                matches!(
                    effect,
                    Effect::Damage(..) | Effect::GiveTags(_) | Effect::TrashUnlessPaid(..)
                ) || reading::trashes_from_rig(effect).is_some()
            };
            let hurts = reading::played(def).iter().flat_map(Effect::all).any(hurts);
            hurts.then(|| corp.scales().playing(def))
        })
    }

    fn purge(&self) -> Option<Choice> {
        (self.viruses() >= MANY_VIRUSES).then(|| self.offered(Choice::Purge))?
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

    /// Pays for what is worth more than it costs. Ending the run is worth what
    /// is in there.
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
        let gives_clicks = |effect: &Effect| matches!(effect, Effect::GainClicks(_));
        let waits = self.places(def).is_some() || reading::played(def).iter().any(gives_clicks);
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
        let how = |card: &Card| {
            let facedown = self.offered(Choice::Install { card: card.id, at });
            // Some agendas are only ever installed face up.
            facedown.or_else(|| self.offered(Choice::InstallFaceup { card: card.id, at }))
        };
        wanted
            .filter_map(|card| Some((how(card)?, worth(card))))
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(choice, _)| choice)
    }

    /// Unscored agendas in remotes, with how many counters each still needs.
    fn agendas(&self) -> impl Iterator<Item = (ObjectId, u32)> {
        self.installed().filter_map(|installed| {
            // Some need fewer than what is printed on them.
            let requirement = installed.requirement?;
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
            let counters = self.places(card.def)?;
            Some((
                self.offered(Choice::Play(card.id))?,
                counters,
                card.def.cost,
                clicks_to_play(card.def),
            ))
        });
        self.agendas().find_map(|(id, needs)| {
            // What lies beside it can place the last ones.
            let beside = self.last_counters(id);
            let needs = needs.saturating_sub(beside);
            if let Some((launch, counters, cost, takes)) = launch {
                // Each counter after those takes a click.
                let rest = needs.saturating_sub(counters);
                if needs >= counters && rest + takes <= clicks && self.credits() >= rest + cost {
                    return Some(launch);
                }
            }
            if needs > clicks
                && let Some((play, more, cost)) = self.more_clicks()
                && needs < clicks + more
                && self.credits() >= needs + cost
            {
                return Some(play);
            }
            let possible = needs > 0 && needs <= clicks && needs <= self.credits();
            possible.then(|| self.offered(Choice::Advance(id)))?
        })
    }

    /// How many counters a card in the same server can place on this once the
    /// clicks are gone, if there will be credits left to rez it.
    fn last_counters(&self, agenda: ObjectId) -> u32 {
        let server = self.view.servers.iter().find(|s| holds(s, agenda));
        let root = server.into_iter().flat_map(|server| &server.root);
        let counters = root.filter_map(|card| {
            let def = card.card.known?.def;
            let counters = places_by_itself(def)?;
            let price = if card.faceup { 0 } else { def.cost };
            let affordable = price + self.view.own.clicks <= self.credits();
            affordable.then_some(counters)
        });
        counters.max().unwrap_or(0)
    }

    /// Whether this can place the last counters an agenda beside it needs.
    fn finishes_an_agenda(&self, id: ObjectId) -> bool {
        let counters = self.def(id).and_then(places_by_itself).unwrap_or(0);
        let server = self.view.servers.iter().find(|s| holds(s, id));
        let mut agendas = self
            .agendas()
            .filter(|(agenda, _)| server.is_some_and(|s| holds(s, *agenda)));
        let ours = self.view.active == Side::Corp && self.view.own.clicks == 0;
        ours && self.can_pay_with_counters(id)
            && agendas.any(|(_, needs)| needs > 0 && needs <= counters)
    }

    /// How many advancement counters an operation would place on a card now.
    fn places(&self, def: &CardDef) -> Option<u32> {
        let counters = places_advancement(def)?;
        Some(reading::amount(&self.view, counters, None))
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
        let replaces_income = self.remote_limit() == Some(1);
        let has_space = self.has_space(server, Some(Use::Bluff(1)))
            || replaces_income && self.has_space(server, Some(Use::Income));
        let ready = self.credits() >= 4 && has_space;
        let bluff = || {
            self.has_space(server, None)
                .then(|| self.install(|used| matches!(used, Use::Bluff(_)), at))?
        };
        ready.then(|| self.install(agenda, at))?.or_else(bluff)
    }

    /// Gets an agenda close enough to score next turn. Any further would only
    /// draw attention. A bluff gets enough counters to look the part.
    fn advance(&self) -> Option<Choice> {
        // Some cards want one scored with a click to spare.
        let mut hand = self.view.own.hand.iter();
        let waits = hand.any(|card| card.def.cost + 2 <= self.credits() && scores(card.def));
        let within = if waits { 2 } else { 3 };
        let agenda = self.agendas().find(|(_, needs)| *needs > within);
        let bluff = || {
            let mut cards = self.installed();
            cards.find(|card| {
                let Some(def) = card.card.known.map(|known| known.def) else {
                    return false;
                };
                let counters = card.counters[Counter::Advancement];
                // Some pass them on to an agenda when it matters.
                let passes_on = def.is_advanceable() && places_by_itself(def).is_some();
                matches!(Use::of(def), Some(Use::Bluff(most)) if counters < most)
                    || (passes_on && counters < 2)
            })
        };
        let target = agenda
            .map(|(id, _)| id)
            .or_else(|| bluff().map(|card| card.card.id))?;
        (self.credits() >= 5).then(|| self.offered(Choice::Advance(target)))?
    }

    fn install_an_asset(&self) -> Option<Choice> {
        let remotes = self.view.servers.iter().filter(|s| s.id.is_remote());
        // One of them has to be left to score in.
        let limit = self.remote_limit();
        let kept = usize::from(self.scoring_remote().is_none());
        let most = limit.map_or(4, |most| most.saturating_sub(kept));
        if self.credits() < 2 {
            return None;
        }
        let income = |at| self.install(|used| used == Use::Income, at);
        if remotes.count() < most {
            return income(Destination::NewRemote);
        }
        // The only one there can be earns its keep until there is an agenda.
        let idle = self.scoring_remote().filter(|remote| {
            let mut hand = self.view.own.hand.iter();
            limit == Some(1)
                && self.has_space(remote, None)
                && !hand.any(|card| is_agenda(card.def))
        });
        income(Destination::Server(idle?.id))
    }

    /// How many remotes the Corp's identity lets it have, if that is limited.
    fn remote_limit(&self) -> Option<usize> {
        let limits = self.view.own.identity.def.constants();
        let limits = limits.filter_map(|constant| match constant {
            Constant::RemoteLimit(most) => Some(*most),
            _ => None,
        });
        limits.min()
    }

    /// Builds somewhere to score, and thickens what is there.
    fn reinforce(&self) -> Option<Choice> {
        if self.credits() < 5 {
            return None;
        }
        let Some(remote) = self.scoring_remote() else {
            // There may be no room for another.
            let mut remotes = self.view.servers.iter().filter(|it| it.id.is_remote());
            let there_is = remotes.next().map(|remote| Destination::Server(remote.id));
            return self
                .install_ice(Destination::NewRemote, true)
                .or_else(|| self.install_ice(there_is?, true));
        };
        let central = |id| {
            let guards = |used| matches!(used, Use::Guard | Use::Prize);
            self.install(guards, Destination::Server(id))
        };
        let at = Destination::Server(remote.id);
        let thin = remote.ice.len() < 2;
        self.install(|used| matches!(used, Use::Guard | Use::Prize), at)
            .or_else(|| {
                self.holds_central_upgrades()
                    .then(|| central(ServerId::Hq).or_else(|| central(ServerId::Rd)))?
            })
            .or_else(|| thin.then(|| self.install_ice(at, true))?)
            .or_else(|| self.protect(2))
    }

    /// Whether there is an upgrade in hand that only goes in a central server.
    fn holds_central_upgrades(&self) -> bool {
        let central = |ability: &Ability| {
            matches!(ability, Ability::Always(Constant::OnlyIn(servers))
                if !servers.include(ServerId::Remote(1)))
        };
        let mut hand = self.view.own.hand.iter();
        hand.any(|card| card.def.abilities.iter().any(central))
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
            .or_else(|| self.first(|choice| matches!(choice, Choice::UsePaid { card, .. } if self.finishes_an_agenda(card))))
            .or_else(|| self.first(|choice| matches!(choice, Choice::UsePaid { card, .. } if self.saves_agendas(card))))
            .or_else(|| self.first(|choice| matches!(choice, Choice::UsePaid { card, ability } if self.is_timely(card, ability))))
            .or_else(|| self.first(|choice| matches!(choice, Choice::UsePaid { card, ability } if self.keeps_out(card, ability))))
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
                if matches!(pick.from[..], [Zone::Discard | Zone::FacedownArchives])
                    && pick.then == Do::ShuffleIntoDeck)
        };
        let paid = |ability: &Ability| {
            matches!(ability, Ability::Paid { effects, .. }
                if effects.iter().flat_map(Effect::all).any(shuffles))
        };
        let able = self
            .def(id)
            .is_some_and(|def| def.abilities.iter().any(paid));
        // One that empties HQ first can hide agendas that pile up there too.
        let hand = self.view.own.hand.iter();
        let flooded = hand.filter(|card| is_agenda(card.def)).count() >= 2;
        able && (self.view.own.discard.iter().any(|card| is_agenda(card.def))
            || flooded && self.def(id).is_some_and(empties_hand))
    }

    /// Whether this is the moment for an ability that does something to the
    /// Runner: purging what is worth purging, or tagging one who has no tag
    /// while the Corp still has clicks to make use of it.
    fn is_timely(&self, id: ObjectId, ability: usize) -> bool {
        let ability = self.def(id).and_then(|def| def.abilities.get(ability));
        let Some(Ability::Paid { effects, .. }) = ability else {
            return false;
        };
        match effects[..] {
            [Effect::Purge] => self.viruses() >= SOME_VIRUSES,
            [Effect::GiveTags(_)] => {
                self.view.tags == 0 && self.view.active == Side::Corp && self.view.own.clicks > 0
            }
            _ => false,
        }
    }

    /// Virus counters on the Runner's cards.
    fn viruses(&self) -> u32 {
        let rig = self.view.rig.iter();
        rig.map(|card| card.counters[Counter::Virus]).sum()
    }

    /// Whether an installed card has the counters its abilities take.
    fn can_pay_with_counters(&self, id: ObjectId) -> bool {
        let Some(installed) = self.installed().find(|card| card.card.id == id) else {
            return false;
        };
        let abilities = self.def(id).map_or(&[][..], |def| &def.abilities[..]);
        let mut costs = abilities.iter().filter_map(|ability| match ability {
            Ability::Paid { costs, .. } => Some(costs),
            _ => None,
        });
        costs.all(|costs| {
            costs.iter().all(|cost| match cost {
                Cost::Counters(kind, amount) => installed.counters[*kind] >= *amount,
                _ => true,
            })
        })
    }

    /// Whether an ability keeps the Runner from an agenda they are about to
    /// get to. It waits until nothing else can.
    fn keeps_out(&self, id: ObjectId, ability: usize) -> bool {
        let last_chance = self
            .view
            .run
            .as_ref()
            .is_some_and(|run| run.ice.is_none() && run.ice_ahead == 0 && !run.successful);
        let identity = Some(self.view.own.identity).filter(|card| card.id == id);
        let def = identity.map(|card| card.def).or_else(|| self.def(id));
        let ability = def.and_then(|def| def.abilities.get(ability));
        let Some(Ability::Paid { costs, effects, .. }) = ability else {
            return false;
        };
        let stops = |effect: &Effect| matches!(effect, Effect::EndRun | Effect::MoveRunner(_));
        // Hiding an agenda in HQ is as good as keeping the Runner out of there.
        let run = self.view.run.as_ref().map(|run| run.bound_for);
        let mut hand = self.view.own.hand.iter();
        let hides =
            |effect: &Effect| matches!(effect, Effect::Pick(pick) if pick.then == Do::Protect);
        if last_chance && effects.iter().any(hides) {
            return run == Some(ServerId::Hq) && hand.any(|card| is_agenda(card.def));
        }
        let price: f32 = costs.iter().map(|cost| price(*cost)).sum();
        last_chance
            && effects.iter().flat_map(Effect::all).any(stops)
            && self.worth_of_ending_the_run() > price
    }

    /// Installs what a card allows: ice in front of whatever has least, an
    /// agenda or something that pays. An agenda is not put where the Runner is
    /// running.
    fn install_for_free(&self) -> Option<Choice> {
        if let Some(Effect::Install(install)) = self.asked_by.map(|asked| asked.effect)
            && install.to == Where::NewRemote
        {
            return self.install_advanced();
        }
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
        // The best that it could still pay for before long.
        let affordable = self.credits() + 3;
        let cost = |choice: &Choice| match choice {
            Choice::Install { card, .. } => self.def(*card).map(|def| def.cost.min(affordable)),
            _ => None,
        };
        let thinnest = thinnest
            .min_by_key(|choice| (ice(choice), Reverse(cost(choice))))
            .copied();
        thinnest
            .or_else(|| self.install_offered_agenda())
            .or_else(|| self.install(|used| used == Use::Income, Destination::NewRemote))
            .or_else(|| self.install_what_it_sees())
            .or_else(|| self.offered(Choice::Pass))
    }

    /// Installs agendas, and what looks like them, where they are advanced as
    /// they arrive. An agenda that takes little scores itself soon enough.
    fn install_advanced(&self) -> Option<Choice> {
        let at = Destination::NewRemote;
        let slow = self.options.iter().copied().filter(|choice| {
            let Choice::Install { card, .. } = choice else {
                return false;
            };
            let kind = self.def(*card).map(|def| def.card_type);
            matches!(kind, Some(CardType::Agenda { requirement, .. }) if requirement >= 3)
        });
        let worth = |choice: &Choice| match choice {
            Choice::Install { card, .. } => self.def(*card).map(CardDef::points),
            _ => None,
        };
        slow.max_by_key(worth)
            .or_else(|| self.install(|used| matches!(used, Use::Bluff(1..)), at))
            .or_else(|| self.no_more())
    }

    /// Puts an agenda in the remote it scores in, if that is free. One that has
    /// to be installed goes anywhere.
    fn install_offered_agenda(&self) -> Option<Choice> {
        let run = self.view.run.as_ref().map(|run| run.server);
        let free = |server: &&ServerView| Some(server.id) != run && self.has_space(server, None);
        let remote = self.scoring_remote().filter(free);
        let to = remote.map(|server| Destination::Server(server.id));
        let is_agenda = |card| self.def(card).is_some_and(is_agenda);
        let into = |wanted: Destination| {
            self.first(|choice| {
                matches!(choice, Choice::Install { card, at } if at == wanted && is_agenda(card))
            })
        };
        let must = self.offered(Choice::Pass).is_none();
        to.and_then(into)
            .or_else(|| must.then(|| into(Destination::NewRemote))?)
    }

    /// Installs something that pays from among the cards it is looking at.
    fn install_what_it_sees(&self) -> Option<Choice> {
        let pays = |card: ObjectId| {
            let mut seen = self.view.own.searching.iter();
            let seen = seen.find(|seen| seen.id == card);
            seen.is_some_and(|card| Use::of(card.def) == Some(Use::Income))
        };
        self.first(|choice| {
            matches!(choice, Choice::Install { card, at: Destination::NewRemote } if pays(card))
        })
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
        if self.def(id).is_some_and(pays_by_counters) {
            return installed.is_some_and(|card| card.counters[Counter::Advancement] >= 3);
        }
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
            (CardType::Upgrade { .. }, None) if self.finishes_an_agenda(id) => true,
            (CardType::Upgrade { .. }, None) if purges(def) => self.viruses() >= SOME_VIRUSES,
            // What refills every turn cannot start too soon.
            (CardType::Upgrade { .. }, None) if refills(def) => self.view.active == Side::Corp,
            // Nor can what works at the end of a turn or before a run gets far.
            (CardType::Upgrade { .. }, None) if works_early(def) => {
                let guarded = server(id).is_some_and(|server| !server.ice.is_empty());
                let ice = self.view.own.hand.iter().any(|card| card.def.is_ice());
                self.view.active == Side::Corp && (guarded || ice)
            }
            // Its last chance is after the Runner decides not to jack out.
            (CardType::Upgrade { .. }, Some(run)) if Use::of(def) == Some(Use::Guard) => {
                let here = server(id).is_some_and(|server| server.id == run.server);
                here && run.ice.is_none() && run.ice_ahead == 0
            }
            // What ends a run on another server costs nothing to hide until then.
            (CardType::Asset { .. }, Some(run)) => {
                let elsewhere = server(id).is_some_and(|server| server.id != run.server);
                let affordable = |ability: &Ability| {
                    matches!(ability, Ability::Paid { costs, .. }
                    if costs.iter().all(|cost| match cost {
                        Cost::RemoveTags(tags) => self.view.tags >= *tags,
                        _ => true,
                    }))
                };
                let mut abilities = def.abilities.iter().enumerate();
                elsewhere
                    && abilities
                        .any(|(index, ability)| affordable(ability) && self.keeps_out(id, index))
            }
            (CardType::Asset { .. }, None) if gives_clicks_once(def).is_some() => {
                self.scores_with_more_clicks(def)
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
                if self.is_a_bomb(id) || pays_by_counters(def) {
                    first && self.hits_hard(id)
                } else if waits {
                    first
                } else {
                    does_something && !reading::is_trap(def) && self.can_pay_with_counters(id)
                }
            }
            _ => false,
        }
    }

    /// Whether the clicks this gives are the ones an agenda needs this turn.
    fn scores_with_more_clicks(&self, def: &CardDef) -> bool {
        let own = &self.view.own;
        if self.view.active != Side::Corp || own.clicks == 0 {
            return false;
        }
        let clicks = own.clicks + gives_clicks_once(def).unwrap_or(0) - 1;
        let can_pay = |counters: u32| def.cost + counters <= self.credits();
        let installed = self
            .agendas()
            .any(|(_, needs)| needs > own.clicks && needs <= clicks && can_pay(needs));
        // One in hand has to be installed first.
        let in_hand = own.hand.iter().any(|card| match card.def.card_type {
            CardType::Agenda { requirement, .. } => requirement < clicks && can_pay(requirement),
            _ => false,
        });
        installed || in_hand
    }

    /// Uses everything it may, but waits with damage until it hurts.
    fn trigger(&self) -> Option<Choice> {
        self.first(|choice| match choice {
            Choice::Trigger(id) => {
                let waits = self.is_a_bomb(id) || self.def(id).is_some_and(pays_by_counters);
                (!waits || self.hits_hard(id))
                    && self.is_worth_its_cost(id)
                    && !self.wastes_ice(id)
                    && !self.leaves_its_post(id)
                    && self.can_spare_cards(id)
            }
            _ => false,
        })
        .or_else(|| self.offered(Choice::Pass))
    }

    /// Whether this would move a card away from where the Corp scores.
    fn leaves_its_post(&self, id: ObjectId) -> bool {
        let here = self.scoring_remote().filter(|server| holds(server, id));
        let moves = |def: &CardDef| {
            let mut effects = def.abilities.iter().flat_map(Ability::effects);
            effects.any(|effect| *effect == Effect::MoveToAnotherRoot)
        };
        here.is_some() && self.def(id).is_some_and(moves)
    }

    /// Whether using this gives up ice the Corp has paid for, or turns up ice
    /// where there is none to turn up.
    fn wastes_ice(&self, id: ObjectId) -> bool {
        let identity = Some(self.view.own.identity).filter(|card| card.id == id);
        let Some(def) = identity.map(|card| card.def).or_else(|| self.def(id)) else {
            return false;
        };
        let run = self.view.run.as_ref();
        let server = run.and_then(|run| self.server(run.server));
        let hidden = server.map_or(0, |server| {
            server.ice.iter().filter(|ice| !ice.faceup).count()
        });
        let optional = def.abilities.iter().filter_map(|ability| match ability {
            Ability::When {
                optional: true,
                effects,
                ..
            } => Some(effects),
            _ => None,
        });
        let mut effects = optional.flatten().flat_map(Effect::all);
        effects.any(|effect| match effect {
            Effect::Pick(pick) if pick.then == Do::Rez => hidden == 0,
            // A credit makes up for only the cheapest ice.
            Effect::Pick(pick)
                if pick.then == Do::Derez && pick.from[..] == [Zone::IceElsewhere] =>
            {
                let here = run.map(|run| run.server);
                let elsewhere = self.view.servers.iter().filter(|it| Some(it.id) != here);
                let ice = elsewhere.flat_map(|server| &server.ice);
                let rezzed = ice.filter(|ice| ice.faceup);
                let mut known = rezzed.filter_map(|ice| ice.card.known);
                !known.any(|card| card.def.cost <= 2)
            }
            // Nothing comes of it but having to pay again.
            Effect::Pick(pick) if pick.then == Do::Derez && pick.after.is_empty() => true,
            Effect::Pick(pick) if pick.then == Do::Derez => {
                hidden == 0 && pick.from[..] == [Zone::Installed(Side::Corp)]
            }
            _ => false,
        })
    }

    /// Whether R&D has enough left for a card that takes several off the top
    /// every time.
    fn can_spare_cards(&self, id: ObjectId) -> bool {
        let identity = self.view.own.identity;
        let looks = |effect: &Effect| matches!(effect, Effect::TakeLookedAt);
        let mut effects = identity.def.abilities.iter();
        let takes = identity.id == id
            && effects.any(|ability| ability.effects().iter().flat_map(Effect::all).any(looks));
        let own = &self.view.own;
        !takes || (own.deck_size > 20 && own.hand.len() <= 4)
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

    /// The card the Runner is most likely to be holding: another copy of one
    /// that was seen, or else one that almost every Runner plays.
    fn name(&self) -> Option<Choice> {
        const EVERYONES: [&str; 2] = ["sure_gamble", "jailbreak"];
        let runner = &self.view.opponent;
        let rig = self.view.rig.iter().filter_map(|card| card.card.known);
        let seen: Vec<Card> = rig.chain(runner.discard.iter().copied()).collect();
        let likely = |choice: &Choice| {
            let Choice::Name(name) = *choice else {
                return 0;
            };
            let copies = seen.iter().filter(|card| card.def.name() == name);
            let unique = copies.clone().any(|card| card.def.unique);
            match copies.count() {
                0 if name.id() == EVERYONES[0] => 3,
                0 if name.id() == EVERYONES[1] => 1,
                1 if !unique => 4,
                2 if !unique => 2,
                _ => 0,
            }
        };
        self.options.iter().copied().max_by_key(likely)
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
            // The Runner must not be able to tell which it was.
            if matches!(effects[..], [Effect::SetOtherSide(_)]) {
                return self.whim(*index);
            }
            if effects.contains(&Effect::EndRun) {
                return self.worth_of_ending_the_run();
            }
            if let [
                Effect::LookAtTop {
                    cards: Amount::Fixed(1),
                    then,
                    ..
                },
            ] = &effects[..]
            {
                return how_common(then);
            }
            if let [Effect::Pay { costs, then }] = &effects[..]
                && then.contains(&Effect::EndRun)
            {
                let price: f32 = costs.iter().map(|cost| price(*cost)).sum();
                return self.worth_of_ending_the_run() - price;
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

    /// Something that looks random but is the same every time it is asked.
    fn whim(&self, index: usize) -> f32 {
        let own = &self.view.own;
        let (credits, turn) = (own.credits as usize, self.view.turn as usize);
        let mixed = turn * 31 + credits * 17 + own.deck_size * 7 + own.hand.len() * 13;
        f32::from(u8::from((mixed / 3 + mixed) % 3 == index % 3))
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
            let places = self
                .places(def)
                .map_or(0.0, |counters| counters as f32 * 2.0);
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
        // What it gives up now goes back into R&D with the rest.
        let hides = self
            .asked_by
            .is_some_and(|asked| empties_hand(asked.card.def));
        if trashes && hides {
            let agenda = |choice| matches!(choice, Choice::Target(id) if self.def(id).is_some_and(is_agenda));
            return self.first(agenda).or_else(|| self.no_more());
        }
        if trashes {
            return self.offered(Choice::Done).or_else(|| self.discard());
        }
        match asked {
            // It pays with the one it will miss least.
            None => return self.cheapest(),
            Some(Effect::Pick(pick)) => match (&pick.from[..], pick.then) {
                ([Zone::LookedAt], Do::Trash) => return self.discard(),
                // The Runner should not know what is in HQ, let alone be paid
                // for it.
                ([Zone::Hand], Do::Reveal) => return self.no_more(),
                ([Zone::Hand], Do::ShuffleIntoDeck | Do::PutOnTop) => {
                    return self.put_back(pick.then);
                }
                (_, Do::SwapWithApproached) => return self.better_ice(),
                (_, Do::Arrange) => return self.next_on_top(),
                (_, Do::Place(Counter::Advancement, _) | Do::MoveCounter(..)) => {
                    return self.best_to_advance();
                }
                ([Zone::Installed(Side::Corp)], Do::Choose) => return self.least_in_need(),
                (
                    [Zone::Installed(Side::Corp)] | [Zone::IceWhereRun | Zone::IceElsewhere],
                    Do::Derez,
                ) => {
                    return self.cheapest();
                }
                ([Zone::FacedownArchives], Do::TurnUp) => return self.discard(),
                _ => {}
            },
            _ => {}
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

impl Corp<'_> {
    fn cheapest(&self) -> Option<Choice> {
        let cost = |choice: &Choice| match choice {
            Choice::Target(id) => self.def(*id).map_or(u32::MAX, |def| def.cost),
            _ => u32::MAX,
        };
        self.options.iter().copied().min_by_key(cost)
    }

    /// A card whose counters would do more good on an agenda, if there is an
    /// agenda that needs them.
    fn least_in_need(&self) -> Option<Choice> {
        let needed = self.agendas().any(|(_, needs)| needs > 0);
        let spare = self.first(
            |choice| matches!(choice, Choice::Target(id) if !self.def(id).is_some_and(is_agenda)),
        );
        spare.filter(|_| needed).or_else(|| self.no_more())
    }

    /// Stops picking.
    fn no_more(&self) -> Option<Choice> {
        self.offered(Choice::Done)
            .or_else(|| self.offered(Choice::Pass))
    }

    /// Hides an agenda from a Runner in HQ on top of R&D, and shuffles back what
    /// it cannot keep.
    fn put_back(&self, then: Do) -> Option<Choice> {
        let own = &self.view.own;
        let run = self.view.run.as_ref().map(|run| run.server);
        let wanted = match then {
            Do::PutOnTop => run == Some(ServerId::Hq),
            _ => i32::try_from(own.hand.len()).is_ok_and(|held| held > own.maximum_hand_size),
        };
        let is_agenda = |id| self.def(id).is_some_and(is_agenda);
        let agenda = || self.first(|choice| matches!(choice, Choice::Target(id) if is_agenda(id)));
        let least = || match then {
            Do::PutOnTop => None,
            _ => self.discard(),
        };
        wanted
            .then(|| agenda().or_else(least))?
            .or_else(|| self.no_more())
    }

    /// The next card to put back on R&D. The Runner gets to see the first of
    /// them, and the Corp draws it.
    fn next_on_top(&self) -> Option<Choice> {
        let worth = |choice: &Choice| match choice {
            Choice::Target(id) => self.def(*id).map_or(0.0, |def| {
                let gains = self.gains(def).unwrap_or(0.0);
                gains - if is_agenda(def) { 20.0 } else { 0.0 }
            }),
            _ => f32::MIN,
        };
        let options = self.options.iter().copied();
        options.max_by(|a, b| worth(a).total_cmp(&worth(b)))
    }

    /// Ice to put in place of the one being approached, if it stops the Runner
    /// better and can be paid for.
    fn better_ice(&self) -> Option<Choice> {
        let worth = |def: &CardDef| (reading::stops_runs(def), def.cost);
        let approached = self.view.run.as_ref().and_then(|run| run.ice);
        let now = approached.and_then(|id| self.def(id)).map(worth);
        let ice = |choice: &Choice| match choice {
            Choice::Target(id) => self
                .def(*id)
                .filter(|def| def.cost <= self.credits())
                .map(worth),
            _ => None,
        };
        let best = self.options.iter().copied().max_by_key(ice);
        best.filter(|best| ice(best) > now)
            .or_else(|| self.no_more())
    }

    /// Agendas gain most from advancement counters, then whatever else counts
    /// them.
    fn best_to_advance(&self) -> Option<Choice> {
        let worth = |choice: &Choice| match choice {
            Choice::Target(id) => self
                .def(*id)
                .map(|def| (true, is_agenda(def), def.is_advanceable(), def.cost))
                .unwrap_or_default(),
            _ => Default::default(),
        };
        self.options.iter().copied().max_by_key(worth)
    }
}

/// How likely the top card of R&D is to be of the kind that this can pick, next
/// to the other kinds.
fn how_common(then: &[Effect]) -> f32 {
    let like = then.iter().find_map(|effect| match effect {
        Effect::Pick(pick) => Some(&pick.like),
        _ => None,
    });
    match like {
        Some(Filter::Ice) => 4.0,
        Some(Filter::Operation) => 3.0,
        Some(Filter::Agenda) => 2.0,
        Some(Filter::Asset) => 1.0,
        _ => 0.0,
    }
}

/// Whether an operation becomes an agenda.
fn scores(def: &CardDef) -> bool {
    let mut effects = reading::played(def).iter();
    effects.any(|effect| matches!(effect, Effect::AddToScoreArea(_)))
}

/// How many clicks an installed card gives when it is trashed for them.
fn gives_clicks_once(def: &CardDef) -> Option<u32> {
    def.abilities.iter().find_map(|ability| match ability {
        Ability::Action { costs, effects, .. } if costs.contains(&Cost::TrashThis) => {
            effects.iter().find_map(|effect| match effect {
                Effect::GainClicks(clicks) => Some(*clicks),
                _ => None,
            })
        }
        _ => None,
    })
}

/// How many clicks it takes to play an operation.
fn clicks_to_play(def: &CardDef) -> u32 {
    let more = def.abilities.iter().map(|ability| match ability {
        Ability::Always(Constant::PlayAlsoCosts(Cost::Clicks(clicks))) => *clicks,
        _ => 0,
    });
    1 + more.sum::<u32>()
}

/// Whether an upgrade has to be face up on the Corp's own turn, or before the
/// Runner gets to the ice.
fn works_early(def: &CardDef) -> bool {
    let cheaper = |ability: &Ability| {
        matches!(ability, Ability::Always(Constant::Change(change))
            if change.stat == Stat::RezCost && change.less)
    };
    let mut at_turn_start = reading::set_off_by(def, &Trigger::TurnBegan);
    let advances = at_turn_start.any(|effect| {
        matches!(effect, Effect::Pick(pick)
            if matches!(pick.then, Do::Place(Counter::Advancement, _)))
    });
    def.abilities.iter().any(cheaper)
        || advances
        || reading::triggers(def).any(|trigger| {
            matches!(
                trigger,
                Trigger::ActionPhaseEnded
                    | Trigger::InstalledInRootHere
                    | Trigger::IceApproachedHere
                    | Trigger::IceEncounteredHere
                    | Trigger::TrashedHere
                    | Trigger::SpentFromCardsHere
                    | Trigger::Scored(Agendas::Any)
                    | Trigger::Stolen(Agendas::Any)
            )
        })
}

/// Whether a card is trashed at the start of a turn for money that depends on
/// how far it has been advanced.
fn pays_by_counters(def: &CardDef) -> bool {
    let mut effects = reading::set_off_by(def, &Trigger::TurnBegan).flat_map(Effect::all);
    effects.any(|effect| {
        matches!(
            effect,
            Effect::GainCredits(Amount::Each(_, Count::Counters(Counter::Advancement)))
        )
    })
}

/// How many advancement counters an installed card places on another when it
/// is used, for nothing but itself or counters of its own.
fn places_by_itself(def: &CardDef) -> Option<u32> {
    def.abilities.iter().find_map(|ability| match ability {
        Ability::Paid { costs, effects, .. }
            if matches!(
                costs[..],
                [Cost::TrashThis | Cost::Counters(Counter::Advancement, _)]
            ) =>
        {
            effects.iter().find_map(|effect| match effect {
                Effect::Pick(pick) => match pick.then {
                    Do::Place(Counter::Advancement, counters) => Some(counters.least()),
                    _ => None,
                },
                _ => None,
            })
        }
        _ => None,
    })
}

/// How many advancement counters an operation places on a card.
fn places_advancement(def: &CardDef) -> Option<Amount> {
    let mut effects = reading::played(def).iter().flat_map(Effect::all);
    effects.find_map(|effect| match effect {
        Effect::Pick(pick) => match pick.then {
            Do::Place(Counter::Advancement, counters) => Some(counters),
            _ => None,
        },
        _ => None,
    })
}

/// Whether it can be used to be rid of virus counters.
fn purges(def: &CardDef) -> bool {
    let purges = |ability: &Ability| matches!(ability, Ability::Paid { effects, .. } if effects[..] == [Effect::Purge]);
    def.abilities.iter().any(purges)
}

/// Whether it puts cards from HQ in Archives to shuffle them into R&D.
fn empties_hand(def: &CardDef) -> bool {
    let picks = |from: Zone, then: Do| {
        let mut effects = def
            .abilities
            .iter()
            .flat_map(Ability::effects)
            .flat_map(Effect::all);
        effects.any(|effect| {
            matches!(effect, Effect::Pick(pick) if pick.from[..] == [from] && pick.then == then)
        })
    };
    picks(Zone::Hand, Do::Trash) && picks(Zone::FacedownArchives, Do::ShuffleIntoDeck)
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
