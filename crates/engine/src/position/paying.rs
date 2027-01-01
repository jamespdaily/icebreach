//! Paying what cards and abilities cost.

use super::effects::Context;
use super::{Frame, Position};
use crate::ability::Filter;
use crate::happening::Happening;
use crate::ongoing::{Spending, is_gear};
use crate::{Card, Choice, Cost, Counter, DecisionKind, Event, ObjectId, Payment, Pile, Side};

/// Credits still to be paid.
#[derive(Clone, Debug)]
pub(super) struct Owed {
    side: Side,
    amount: u32,
    spending: Spending,
    /// Cards whose credits have been spent, or kept.
    settled: Vec<ObjectId>,
    /// Whether any came from a card yet.
    from_cards: bool,
}

impl Position {
    pub(super) fn pay_all(&mut self, costs: &[Cost], context: Context, events: &mut Vec<Event>) {
        for cost in costs {
            self.pay(*cost, context, events);
        }
    }

    /// Has someone pay credits for an ability of a card.
    pub(super) fn owe_for(&mut self, context: Context, credits: u32) {
        if context.side == Side::Runner && credits > 0 {
            self.note_corp_cost(context.source);
        }
        self.owe(context.side, credits, Spending::Using(context.source));
    }

    /// Lets the Corp's cards hear that this card had the Runner spend or lose
    /// credits, if it is one of the Corp's and there is a run.
    pub(super) fn note_corp_cost(&mut self, source: Card) {
        if source.def.side == Side::Corp && self.state.run.is_some() {
            self.announce(Happening::CorpCostRunnerInRun);
        }
    }

    /// Lets a player split a cost between their pool and cards with credits for
    /// it, such as Overclock, one card at a time. They are asked only if there
    /// is more than one way to.
    pub(super) fn pay_step(&mut self, owed: Owed, events: &mut Vec<Event>) {
        let Owed {
            side,
            amount,
            spending,
            ref settled,
            ..
        } = owed;
        let mut purses = self.state.purses(side, spending);
        purses.retain(|(card, _)| !settled.contains(card));
        let Some(&(card, credits)) = purses.first() else {
            let on = spending.told(side);
            self.state.spend_credits(side, amount, on, events);
            return;
        };
        let elsewhere: u32 = purses.iter().skip(1).map(|(_, credits)| credits).sum();
        let elsewhere = elsewhere + self.state.pool_for(side, spending);
        let least = amount.saturating_sub(elsewhere);
        let most = amount.min(credits);
        if least == most {
            self.pay_from(owed, card, most, events);
        } else {
            self.frames.push(Frame::Pay(owed));
            let options = (least..=most).rev();
            let options = options.map(|credits| Choice::PayFromCard { card, credits });
            self.ask(side, DecisionKind::SplitPayment, options.collect());
        }
    }

    /// Pays this much of what is owed from one card, and goes on to the rest.
    pub(super) fn pay_from(
        &mut self,
        mut owed: Owed,
        card: ObjectId,
        credits: u32,
        events: &mut Vec<Event>,
    ) {
        let on = owed.spending.told(owed.side);
        owed.amount -= credits;
        owed.settled.push(card);
        // Whatever this sets off waits until all of it is paid.
        if credits > 0
            && !std::mem::replace(&mut owed.from_cards, true)
            && let Some(run) = &self.state.run
        {
            self.announce(Happening::SpentFromCards(run.server));
        }
        let installed = self.state.find_installed(card).filter(|_| credits > 0);
        if let Some(from) = installed.map(|installed| installed.card) {
            self.announce(Happening::SpentFromInstalled(from));
            self.note_use(from);
        }
        self.frames.push(Frame::Pay(owed));
        if credits > 0
            && let Some(emptied) = self.state.spend_hosted(card, credits, on, events)
        {
            self.announce(Happening::Emptied(emptied, Counter::Credit));
        }
    }

    /// Has a player pay credits next.
    pub(super) fn owe(&mut self, side: Side, amount: u32, spending: Spending) {
        self.frames.push(Frame::Pay(Owed {
            side,
            amount,
            spending,
            settled: Vec::new(),
            from_cards: false,
        }));
    }

    /// Charges for an ability. Some costs are paid only once whatever is on the
    /// stack above them is done, so push the result first.
    pub(super) fn pay(&mut self, cost: Cost, context: Context, events: &mut Vec<Event>) {
        let Context { side, source, .. } = context;
        match (cost, side) {
            (Cost::Credits(amount), _) => self.owe_for(context, amount),
            (Cost::CreditsPerAdvancedIce(each), _) => {
                let ice = self.state.advanced_ice_around(source.id);
                self.owe_for(context, each * ice);
            }
            (Cost::Clicks(amount), _) => {
                for _ in 0..amount {
                    self.state.spend_click(side, events);
                }
            }
            (Cost::LoseClicks(amount), _) => self.state.lose_clicks(side, amount, events),
            (Cost::Counters(counter, amount), _) => {
                self.spend_counters(source.id, counter, amount, events);
            }
            (Cost::CreditPerSubroutine, _) => {
                let credits = self.state.credits_for_subroutines();
                self.owe(side, credits, Spending::Using(source));
            }
            (Cost::DerezThis, _) => self.state.derez(source.id, events),
            (Cost::AddThisToHand, _) => self.state.give_back(source.id, Pile::Hand, events),
            (Cost::TrashTopOfDeck, Side::Corp) => self.sabotage(&[], 1, events),
            (Cost::TrashTopOfDeck, Side::Runner) => self.state.trash_from_top(side, 1, events),
            (Cost::TakeBadPublicity(amount), _) => self.take_bad_publicity(amount, events),
            (Cost::StealthCredits(amount), _) => {
                self.owe(side, amount, Spending::Stealth(Some(source)));
            }
            (Cost::StealthForAccessed, _) => {
                let accessed = self.state.accessing.map_or(0, |a| a.card.def.cost);
                self.owe(side, accessed, Spending::Stealth(Some(source)));
            }
            (
                Cost::TrashAnother
                | Cost::TrashResource
                | Cost::TrashProgram
                | Cost::TakeBackGear
                | Cost::VirusCounters(_)
                | Cost::HostFacedown(_)
                | Cost::ReturnHosted(_)
                | Cost::DerezOther(_)
                | Cost::TrashWhereAttacked(_),
                _,
            ) => {
                let left = match cost {
                    Cost::VirusCounters(counters) => counters as usize,
                    Cost::ReturnHosted(cards) => cards,
                    _ => 1,
                };
                self.frames.push(Frame::PickToPay {
                    side,
                    payment: Payment { card: source, cost },
                    left,
                });
            }
            (Cost::RevealAndTrashThis, _) => {
                self.state.showed.push(side);
                self.trash_from_hand(side, &[source.id], true, events);
            }
            (Cost::HostBadPublicity, _) => {
                self.state.remove_bad_publicity(1, events);
                self.state
                    .place(source.id, Counter::BadPublicity, 1, events);
            }
            (Cost::JackOut, _) => self.jack_out(events),
            (Cost::TrashAtRandom(cards), _) => {
                let cards = self.state.at_random(side, cards);
                let cards: Vec<ObjectId> = cards.iter().map(|card| card.id).collect();
                self.trash_from_hand(side, &cards, true, events);
            }
            (Cost::BottomAtRandom(cards), _) => {
                for card in self.state.at_random(side, cards) {
                    self.state.put_on_bottom(card.id, events);
                }
            }
            (Cost::TrashThis, _) => self.state.trash_own(source.id, events),
            (Cost::TrashWhileAccessed, _) => self.state.trash_accessed(events),
            (Cost::RemoveThis, _) => self.state.remove_from_game(source.id, events),
            (Cost::TrashHardwareFromHand, _) => self.frames.push(Frame::TrashFromHand {
                side,
                cards: 1,
                like: &Filter::Hardware,
                revealed: false,
                chosen: Vec::new(),
            }),
            (Cost::TrashFromHand(cards) | Cost::RevealAndTrash(cards), _) => {
                self.frames.push(Frame::TrashFromHand {
                    side,
                    cards,
                    like: &Filter::Any,
                    revealed: matches!(cost, Cost::RevealAndTrash(_)),
                    chosen: Vec::new(),
                });
            }
            (Cost::Forfeit, _) => self.frames.push(Frame::Forfeit(side)),
            (Cost::ForfeitThis, _) => self.forfeit(side, context.source.id, events),
            (Cost::TakeTags(amount), _) => self.give_tags(amount, events),
            (Cost::RemoveTags(tags), _) => self.remove_tags(side, tags, events),
            (Cost::TagsForStolen, _) => {
                let tags = self.state.tags_for_stolen();
                self.choose_tags(tags, None, events);
            }
            (Cost::Suffer(kind, amount), _) => {
                self.state.damage(side, kind, amount, events);
            }
            (Cost::TurnHostedDown, _) => {
                let faceup = self.state.hosted_faceup(source.id);
                let first = &faceup[..faceup.len().min(1)];
                self.state.turn_hosted(first, true, events);
            }
        }
    }

    /// Has a player pick cards to pay with, unless they have no choice.
    pub(super) fn pick_to_pay_step(
        &mut self,
        side: Side,
        payment: Payment,
        left: usize,
        events: &mut Vec<Event>,
    ) {
        let cards = self.cards_to_pay_with(side, payment);
        match (payment.cost, &cards[..]) {
            (_, []) => {}
            (Cost::VirusCounters(_), [only]) => {
                let left = u32::try_from(left).expect("it came from one");
                self.spend_counters(*only, Counter::Virus, left, events);
            }
            (Cost::DerezOther(_) | Cost::TrashWhereAttacked(_), [only]) => {
                self.pay_with(payment, *only, events);
            }
            (Cost::ReturnHosted(_), cards) if cards.len() <= left => {
                for card in cards {
                    self.pay_with(payment, *card, events);
                }
            }
            (_, cards) => {
                let options = cards.iter().map(|card| Choice::Target(*card)).collect();
                self.frames.push(Frame::PickToPay {
                    side,
                    payment,
                    left,
                });
                self.ask(side, DecisionKind::Target, options);
                if let Some(decision) = &mut self.decision {
                    decision.paying = Some(payment);
                }
            }
        }
    }

    /// The cards a player can pick from to pay this.
    fn cards_to_pay_with(&self, side: Side, payment: Payment) -> Vec<ObjectId> {
        let Payment { card: source, cost } = payment;
        let state = &self.state;
        let others = |like: &Filter| {
            let others = state
                .installed(side)
                .filter(|card| card.card.id != source.id);
            let like = others.filter(|card| like.fits(card.card, Some(card), state.turn));
            like.map(|card| card.card.id).collect()
        };
        match cost {
            Cost::TrashAnother => others(&Filter::Any),
            Cost::TrashResource => others(&Filter::Resource),
            Cost::TrashProgram => others(&Filter::Program),
            Cost::TakeBackGear => {
                let cards = state.installed(side).map(|installed| installed.card);
                cards
                    .filter(|card| is_gear(*card))
                    .map(|card| card.id)
                    .collect()
            }
            Cost::VirusCounters(_) => {
                let cards = state.installed(side);
                let infected = cards.filter(|card| card.counters[Counter::Virus] > 0);
                infected.map(|card| card.card.id).collect()
            }
            Cost::HostFacedown(_) => {
                let hand = state.players[side].hand.iter();
                hand.map(|card| card.id).collect()
            }
            Cost::ReturnHosted(_) => state.hosted_on(source.id).map(|card| card.id).collect(),
            Cost::DerezOther(subtype) => {
                let ice = state.rezzed_ice(subtype).map(|ice| ice.id);
                ice.filter(|id| *id != source.id).collect()
            }
            Cost::TrashWhereAttacked(subtype) => {
                let cards = state.rezzed_where_attacked(subtype);
                cards.into_iter().map(|card| card.id).collect()
            }
            other => unreachable!("{other:?} does not ask for cards this way"),
        }
    }

    /// Pays part of a cost with the card that was picked.
    pub(super) fn pay_with(&mut self, payment: Payment, id: ObjectId, events: &mut Vec<Event>) {
        match payment.cost {
            Cost::TrashAnother | Cost::TrashResource | Cost::TrashProgram => {
                self.state.cost_of_trashed = self.installed_mut(id).card.def.cost;
                self.state.trash_own(id, events);
            }
            Cost::TakeBackGear => {
                self.state.cost_of_trashed = self.installed_mut(id).card.def.cost;
                self.state.give_back(id, Pile::Hand, events);
            }
            Cost::VirusCounters(_) => self.spend_counters(id, Counter::Virus, 1, events),
            Cost::HostFacedown(_) => self.state.put_onto(id, payment.card.id, false, events),
            Cost::ReturnHosted(_) => self.state.give_back(id, Pile::Hand, events),
            Cost::DerezOther(_) => self.state.derez(id, events),
            Cost::TrashWhereAttacked(_) => self.state.trash_own(id, events),
            other => unreachable!("{other:?} does not ask for cards this way"),
        }
    }
}
