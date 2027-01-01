//! Carrying out what a player picked.

use super::actions::{PURGE_CLICKS, TAG_ACTION_COST, scoring_costs};
use super::effects::Context;
use super::turn::TurnStep;
use super::{Frame, Position};
use crate::ability::{Cost, Counter};
use crate::happening::Happening;
use crate::ongoing::Spending;
use crate::state::STARTING_HAND;
use crate::{Ability, Choice, Effect, Event, ObjectId, Side, SpentOn};

impl Position {
    /// Carries out a legal choice.
    pub fn answer(&mut self, side: Side, choice: Choice, events: &mut Vec<Event>) {
        // A program trashed to fit the others in is no action.
        if matches!(
            self.frames.last(),
            Some(Frame::Turn(_, TurnStep::AfterAction))
        ) && !matches!(choice, Choice::Trash(_))
        {
            self.state.this_turn.actions.push(choice);
        }
        match choice {
            Choice::Keep | Choice::EndTurn => {}
            Choice::Mulligan => {
                self.state.return_hand_to_deck(side, events);
                self.state.draw(side, STARTING_HAND, events);
            }
            Choice::GainCredit => {
                self.state.spend_click(side, events);
                self.state.gain_credits(side, 1, None, events);
            }
            Choice::Draw => {
                self.state.spend_click(side, events);
                let cards = self.state.basic_draw(side);
                self.draw(side, cards, events);
            }
            Choice::Play(id) => {
                if matches!(self.frames.last(), Some(Frame::MayPlay)) {
                    self.frames.pop();
                } else {
                    self.state.spend_click(side, events);
                }
                self.play(side, id, events);
            }
            Choice::Install { card, at } => self.install(side, card, at, false, events),
            Choice::InstallFaceup { card, at } => self.install(side, card, at, true, events),
            Choice::RemoveTag => {
                self.state.spend_click(side, events);
                self.state
                    .spend_credits(side, TAG_ACTION_COST, SpentOn::RemovingTags, events);
                self.remove_tags(side, 1, events);
            }
            Choice::TrashResource(id) => {
                self.state.spend_click(side, events);
                self.state
                    .spend_credits(side, TAG_ACTION_COST, SpentOn::Trashing, events);
                let resource = self.installed_mut(id).card;
                let tax = self.state.trashing_tax(resource);
                self.frames.push(Frame::TrashResource(id));
                if tax > 0 {
                    let context = Context::new(side, resource);
                    self.pay(Cost::TrashFromHand(tax), context, events);
                }
            }
            Choice::Purge => {
                for _ in 0..PURGE_CLICKS {
                    self.state.spend_click(side, events);
                }
                self.purge(events);
            }
            Choice::Advance(id) => {
                self.state.spend_click(side, events);
                self.state
                    .spend_credits(side, 1, SpentOn::Advancing, events);
                let installed = self.installed_mut(id);
                let counters = &mut installed.counters[Counter::Advancement];
                let untouched = *counters == 0;
                *counters += 1;
                events.push(Event::Advanced { card: id });
                self.announce(Happening::Advanced {
                    card: id,
                    untouched,
                });
            }
            Choice::Use { card: id, ability } => {
                self.state.spend_click(side, events);
                let card = self.usable(id);
                let Ability::Action { costs, effects, .. } = &card.def.abilities[ability] else {
                    unreachable!("only actions are offered");
                };
                self.state.this_turn.used.push((id, ability));
                let context = Context::new(side, card);
                self.frames.push(Frame::Finished(card));
                self.use_ability(context, effects, events);
                if self.state.find_installed(id).is_some() {
                    self.announce(Happening::TookActionOn(card));
                }
                self.pay_all(costs, context, events);
            }
            Choice::Prevent(id) => self.prevent(id, events),
            Choice::Discard(id) => match self.frames.last_mut() {
                Some(Frame::DiscardDownTo { chosen, .. } | Frame::TrashFromHand { chosen, .. }) => {
                    chosen.push(id);
                }
                other => unreachable!("cards leave a hand for a reason, not {other:?}"),
            },
            Choice::Trash(id) => self.state.trash_own(id, events),
            Choice::Forfeit(id) => {
                self.frames.pop();
                self.forfeit(side, id, events);
            }
            Choice::Done => match self.frames.pop() {
                Some(Frame::SaveCards {
                    context,
                    effect,
                    saved,
                }) => self.trash_unsaved(context, effect, &saved, events),
                Some(Frame::Install) => self.pay_to_install(),
                Some(Frame::Pick {
                    context,
                    pick,
                    chosen,
                    ..
                }) => self.finish_pick(pick, &chosen, context, events),
                Some(Frame::Sabotage { cards, chosen, .. }) => {
                    self.sabotage(&chosen, cards - chosen.len(), events);
                }
                _ => {}
            },
            Choice::Rez(id) => self.begin_rez(id, None, events),
            Choice::RezWith { card, cost } => self.begin_rez(card, Some(cost), events),
            Choice::Score(id) => {
                if matches!(self.frames.last(), Some(Frame::MayScore)) {
                    self.frames.pop();
                }
                self.acted();
                self.frames.push(Frame::Score(id));
                let card = self.installed_mut(id).card;
                let costs = scoring_costs(card);
                self.pay_all(&costs, Context::new(side, card), events);
            }
            Choice::Trigger(id) => self.resolve_pending(id, events),
            Choice::Target(id) => match self.frames.last_mut() {
                Some(Frame::Pick { chosen, .. } | Frame::Sabotage { chosen, .. }) => {
                    chosen.push(id);
                }
                Some(Frame::SaveCards { effect, saved, .. }) => {
                    saved.push(id);
                    if let Effect::TrashUnlessPaid(_, credits) = effect {
                        self.owe(side, *credits, Spending::Other);
                    }
                }
                Some(Frame::PickToPay { payment, left, .. }) => {
                    *left -= 1;
                    let (payment, done) = (*payment, *left == 0);
                    if done {
                        self.frames.pop();
                    }
                    self.pay_with(payment, id, events);
                }
                Some(&mut Frame::Search { to_top }) => {
                    self.frames.pop();
                    self.found(side, Some(id), to_top, events);
                }
                Some(Frame::TakeFromTop) => {
                    self.frames.pop();
                    self.state.looking = None;
                    self.state.take_from_top(id, events);
                }
                other => unreachable!("cards are picked for an effect, not {other:?}"),
            },
            Choice::Option(index) => match self.frames.pop() {
                Some(Frame::OneOf {
                    context,
                    effect,
                    taken,
                }) => self.take_option(context, effect, taken, index),
                other => unreachable!("options are picked for an effect, not {other:?}"),
            },
            Choice::Run(server) => match self.frames.pop() {
                Some(Frame::ChooseServer { context, plan }) => {
                    self.announce_run(server, Some((context.source, context.it, plan)), events);
                }
                Some(Frame::Detour(card, detour)) => {
                    self.state.redirect(server, events);
                    if let Some(cost) = detour.cost {
                        self.pay(cost, Context::new(side, card), events);
                    }
                }
                turn => {
                    self.frames.extend(turn);
                    self.state.spend_click(side, events);
                    self.announce_run(server, None, events);
                }
            },
            Choice::UsePaid { card, ability } => {
                self.acted();
                self.use_paid(side, card, ability, events);
            }
            Choice::Break(index) => match self.frames.last_mut() {
                Some(Frame::Break {
                    with,
                    left,
                    each,
                    broken_any,
                }) => {
                    *left -= 1;
                    *broken_any = true;
                    let (with, each) = (*with, *each);
                    self.break_subroutine(index, with, each, events);
                }
                other => unreachable!("an icebreaker breaks subroutines, not {other:?}"),
            },
            Choice::Bid(credits) => match self.frames.pop() {
                Some(Frame::Psi {
                    context,
                    effect,
                    corp,
                }) => self.bid(context, effect, corp, credits, events),
                Some(Frame::Trace {
                    context,
                    effect,
                    base,
                    strength,
                }) => self.spend_on_trace(context, effect, base, strength, credits, events),
                Some(Frame::PayAsMany { context, effect }) => {
                    self.state.just_paid = credits;
                    if let Effect::PayAsMany(_, then) = effect
                        && credits > 0
                    {
                        self.resolve(context, then);
                        self.owe(side, credits, Spending::Other);
                    }
                }
                other => unreachable!("nothing else asks how much to spend, not {other:?}"),
            },
            Choice::HostInstead { card, on } => self.state.host_instead(card, on, events),
            Choice::Resolve { card, subroutine } => {
                let trash_first = matches!(
                    self.frames.pop(),
                    Some(Frame::ChooseSubroutine { trash_first: true })
                );
                self.resolve_subroutine(card, subroutine, trash_first, events);
            }
            Choice::RemoveTags(tags) => {
                self.frames.pop();
                self.remove_tags_for(tags, events);
            }
            Choice::JackOut => self.jack_out(events),
            Choice::Continue => {}
            Choice::Pay(Cost::TrashAtRandom(cards)) => {
                self.frames.pop();
                let trashed = self.state.at_random(side, cards);
                let trashed: Vec<ObjectId> = trashed.iter().map(|card| card.id).collect();
                self.state
                    .trash_from_hand(side, side, &trashed, true, events);
                self.end_the_run();
                self.announce(Happening::TrashedFromHand(side));
            }
            Choice::Pay(cost) => {
                let Some(Frame::Unless { context, .. }) = self.frames.pop() else {
                    unreachable!("only a threat asks for one of several costs");
                };
                let side = Side::Runner;
                self.pay(cost, Context { side, ..context }, events);
            }
            Choice::PayFromCard { card, credits } => match self.frames.pop() {
                Some(Frame::Pay(owed)) => self.pay_from(owed, card, credits, events),
                other => unreachable!("only costs are split, not {other:?}"),
            },
            Choice::Name(name) => {
                self.frames.pop();
                self.state.named = Some(name.id());
                events.push(Event::Named { side, name });
            }
            Choice::Access(candidate) => self.access(candidate, events),
            Choice::TrashAccessed => self.pay_to_trash(events),
            Choice::TrashAccessedWith(id) => self.trash_accessed_with(id, events),
            Choice::Steal => self.pay_to_steal(events),
            Choice::Server(server) => match self.frames.pop() {
                Some(Frame::MoveToRoot(id)) => self.move_to_root(id, server, events),
                Some(Frame::NameServer(card)) => {
                    self.state.chosen_servers.push((card.id, server));
                    events.push(Event::ServerChosen { card, server });
                }
                other => unreachable!("servers are chosen for a card, not {other:?}"),
            },
            Choice::Pass => match self.frames.last_mut() {
                Some(Frame::Reaction(_)) => self.decline(side),
                Some(&mut Frame::Search { to_top }) => {
                    self.frames.pop();
                    self.found(side, None, to_top, events);
                }
                Some(Frame::TakeFromTop) => {
                    self.frames.pop();
                    self.state.looking = None;
                }
                Some(Frame::Sabotage { cards, .. }) => {
                    let cards = *cards;
                    self.frames.pop();
                    self.sabotage(&[], cards, events);
                }
                Some(&mut Frame::InstallFrom { install, .. }) => {
                    self.frames.pop();
                    self.stop_searching(install, side, events);
                }
                Some(&mut Frame::Pick { context, pick, .. }) => {
                    self.frames.pop();
                    self.finish_pick(pick, &[], context, events);
                }
                Some(
                    Frame::MayPlay
                    | Frame::MayRez(_)
                    | Frame::MayScore
                    | Frame::ChooseServer { .. }
                    | Frame::ChooseSubroutine { .. }
                    | Frame::NameServer(_)
                    | Frame::Detour(..)
                    | Frame::HoldOut,
                ) => {
                    self.frames.pop();
                }
                // The Runner leaves whatever came in during the breach alone.
                Some(Frame::Accesses) => {
                    self.frames.pop();
                    self.state.end_breach();
                }
                Some(Frame::Unless { context, effects }) => {
                    let (context, effects) = (*context, *effects);
                    self.frames.pop();
                    self.resolve(context, effects);
                }
                Some(Frame::Access(_)) => {}
                Some(Frame::Threatened { side, chances, .. }) => {
                    *side = side.opponent();
                    *chances -= 1;
                }
                _ => self.pass_priority(),
            },
        }
    }
}
