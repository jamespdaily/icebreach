//! Plays the Corp by simple rules: make money, put ice in front of what
//! matters, then score behind it. It decides from what the Corp can see and
//! never looks at the Runner's hand. A proper opponent comes later.

use icebreach_engine::{
    CardDef, CardType, Choice, Counter, DecisionKind, Destination, Game, InstalledView, ObjectId,
    ServerId, ServerView, Side, View,
};

use crate::scoreboard::Player;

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
    };
    let choice = match decision.kind {
        DecisionKind::Mulligan => corp.mulligan(),
        DecisionKind::Action => corp.action(),
        DecisionKind::Window => corp.window(),
        DecisionKind::Discard => corp.discard(),
        DecisionKind::Target => corp.target(),
        DecisionKind::MakeRoom => corp.offered(Choice::Done),
        DecisionKind::Trigger => corp.trigger(),
        DecisionKind::Option => corp.option(),
        DecisionKind::Search => corp.search(),
        _ => corp.first(|choice| choice != Choice::Pass),
    };
    choice.or_else(|| decision.options.first().copied())
}

/// Ice the Corp would rather have in front of a remote, best first. All of it
/// can end a run. The rest does more good in front of HQ and R&D.
const FOR_REMOTES: [&str; 4] = ["bran_1_0", "pharos", "palisade", "whitespace"];

/// Cards that gain from being advanced and might be taken for an agenda, with
/// how many counters to put on each.
const BLUFFS: [(&str, u32); 2] = [("urtica_cipher", 1), ("clearinghouse", 4)];

/// Virus counters worth giving up a whole turn to be rid of.
const MANY_VIRUSES: u32 = 6;

struct Corp<'a> {
    view: View,
    options: &'a [Choice],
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
            .or_else(|| self.play("government_subsidy"))
            .or_else(|| self.play("hedge_fund"))
            .or_else(|| self.first(|choice| matches!(choice, Choice::TrashResource(_))))
            .or_else(|| self.protect(1))
            .or_else(|| self.install_an_agenda())
            .or_else(|| self.advance())
            .or_else(|| self.install_an_asset())
            .or_else(|| self.reinforce())
            .or_else(|| self.draw())
            .or_else(|| self.first(|choice| matches!(choice, Choice::Use(_))))
            .or_else(|| self.advance_ice())
            .or_else(|| self.offered(Choice::GainCredit))
    }

    /// Makes a tagged Runner pay for it with a program or hardware.
    fn punish(&self) -> Option<Choice> {
        let mut rig = self.view.rig.iter().filter_map(|card| card.card.known);
        let worth_it = rig.any(|card| {
            matches!(
                card.def.card_type,
                CardType::Program { .. } | CardType::Hardware { .. }
            )
        });
        worth_it.then(|| self.play("retribution"))?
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

    /// Strengthens ice that gains from it. Built to Last makes the first
    /// counter on each piece pay for itself.
    fn advance_ice(&self) -> Option<Choice> {
        let pays = self.view.own.identity.id == "weyland_consortium_built_to_last";
        let mut ice = self.view.servers.iter().flat_map(|server| &server.ice);
        ice.find_map(|ice| {
            let wanted = match ice.counters[Counter::Advancement] {
                0 if pays => true,
                counters => counters < 3 && self.credits() >= 10,
            };
            wanted.then(|| self.offered(Choice::Advance(ice.card.id)))?
        })
    }

    fn play(&self, card: &str) -> Option<Choice> {
        let mut copies = self.view.own.hand.iter().filter(|c| c.def.id == card);
        copies.find_map(|card| self.offered(Choice::Play(card.id)))
    }

    /// Installs a copy of the first of these cards in hand.
    fn install(&self, cards: &[&str], at: Destination) -> Option<Choice> {
        let hand = &self.view.own.hand;
        cards.iter().find_map(|wanted| {
            let card = hand.iter().find(|card| card.def.id == *wanted)?.id;
            self.offered(Choice::Install { card, at })
        })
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
        // At the start of a turn everything was installed earlier, so Seamless
        // Launch can reach it: 2 counters for 1 click and 1 credit.
        let launch = self.play("seamless_launch").filter(|_| clicks == 3);
        self.agendas().find_map(|(id, needs)| {
            if launch.is_some() && (2..=4).contains(&needs) && self.credits() >= needs - 1 {
                return launch;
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
        let suits = |card: &&icebreach_engine::Card| FOR_REMOTES.contains(&card.def.id) == remote;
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
    fn has_space(&self, server: &ServerView, replacing: &str) -> bool {
        let mut root = server.root.iter().filter_map(|card| card.card.known);
        root.all(|card| {
            matches!(card.def.card_type, CardType::Upgrade { .. }) || card.def.id == replacing
        })
    }

    /// Installs an agenda, or something the Runner might take for one.
    fn install_an_agenda(&self) -> Option<Choice> {
        let agendas = [
            "above_the_law",
            "offworld_office",
            "send_a_message",
            "superconducting_hub",
        ];
        let Some(server) = self.scoring_remote() else {
            // No ice to spare, but money enough to rush it out in the open.
            let rich = self.credits() >= 15 && self.agendas().next().is_none();
            return rich.then(|| self.install(&agendas, Destination::NewRemote))?;
        };
        let at = Destination::Server(server.id);
        let ready = self.credits() >= 4 && self.has_space(server, "urtica_cipher");
        let bluff = || {
            self.has_space(server, "")
                .then(|| self.install(&BLUFFS.map(|(card, _)| card), at))?
        };
        ready.then(|| self.install(&agendas, at))?.or_else(bluff)
    }

    /// Gets an agenda close enough to score next turn. Any further would only
    /// draw attention. A bluff gets enough counters to look the part.
    fn advance(&self) -> Option<Choice> {
        let agenda = self.agendas().find(|(_, needs)| *needs > 3);
        let bluff = || {
            let mut cards = self.installed();
            cards.find(|card| {
                let name = card.card.known.map(|known| known.def.id);
                let mut bluffs = BLUFFS.iter();
                bluffs.any(|(id, most)| {
                    name == Some(*id) && card.counters[Counter::Advancement] < *most
                })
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
        let assets = ["nico_campaign", "regolith_mining_license"];
        self.install(&assets, Destination::NewRemote)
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
        self.install(&["manegarm_skunkworks", "malapert_data_vault"], at)
            .or_else(|| thin.then(|| self.install_ice(at, true))?)
            .or_else(|| self.protect(2))
    }

    fn draw(&self) -> Option<Choice> {
        let few = self.view.own.hand.len() < 4 && self.view.own.deck_size > 4;
        (few && self.credits() >= 5).then(|| self.offered(Choice::Draw))?
    }

    fn window(&self) -> Option<Choice> {
        // The vault has to be face up before the agenda beside it is scored.
        self.first(|choice| matches!(choice, Choice::Rez(id) if self.is_ready_vault(id)))
            .or_else(|| self.first(|choice| matches!(choice, Choice::Score(_))))
            .or_else(|| {
                self.first(|choice| matches!(choice, Choice::Rez(id) if self.should_rez(id)))
            })
            .or_else(|| self.offered(Choice::Pass))
    }

    /// Whether this is Malapert Data Vault next to an agenda about to be
    /// scored.
    fn is_ready_vault(&self, id: ObjectId) -> bool {
        let is_vault = self
            .def(id)
            .is_some_and(|def| def.id == "malapert_data_vault");
        let mut servers = self.view.servers.iter();
        let beside = servers.find(|server| holds(server, id));
        is_vault
            && beside.is_some_and(|server| {
                let mut root = server.root.iter();
                root.any(|card| self.offered(Choice::Score(card.card.id)).is_some())
            })
    }

    /// Whether Clearinghouse would do enough damage to be worth setting off.
    fn hits_hard(&self, id: ObjectId) -> bool {
        let counters = self
            .installed()
            .find(|installed| installed.card.id == id)
            .map_or(0, |installed| installed.counters[Counter::Advancement]);
        counters >= 3 || counters as usize > self.view.opponent.hand_size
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
            // Its last chance is after the Runner decides not to jack out.
            (CardType::Upgrade { .. }, Some(run)) if def.id != "malapert_data_vault" => {
                let here = server(id).is_some_and(|server| server.id == run.server);
                here && run.ice.is_none() && run.ice_ahead == 0
            }
            (CardType::Asset { .. }, None) if self.view.active == Side::Corp => match def.id {
                // The Corp's turn has a window before it formally begins
                // [5.6.1b]. Rezzed there, this pays at once and warns the
                // Runner of nothing. Any later and it waits a turn.
                "nico_campaign" => self.view.own.clicks == 3,
                "clearinghouse" => self.view.own.clicks == 3 && self.hits_hard(id),
                "urtica_cipher" => false,
                _ => true,
            },
            _ => false,
        }
    }

    /// Uses everything it may, but keeps Clearinghouse until it hurts.
    fn trigger(&self) -> Option<Choice> {
        self.first(|choice| match choice {
            Choice::Trigger(id) => {
                let waits = self.def(id).is_some_and(|def| def.id == "clearinghouse");
                !waits || self.hits_hard(id)
            }
            _ => false,
        })
        .or_else(|| self.offered(Choice::Pass))
    }

    /// Two cards let the Corp pick between things.
    fn option(&self) -> Option<Choice> {
        let opponent = &self.view.opponent;
        let encounter = self.view.run.as_ref().filter(|run| run.encounter.is_some());
        let second = if let Some(run) = encounter {
            // Ballista: trash a program, or end the run. An agenda inside
            // matters more than a program.
            let mut rig = self.view.rig.iter().filter_map(|card| card.card.known);
            let program = rig.any(|card| matches!(card.def.card_type, CardType::Program { .. }));
            let agenda = self.server(run.server).is_some_and(|server| {
                let mut root = server.root.iter().filter_map(|card| card.card.known);
                root.any(|card| is_agenda(card.def))
            });
            agenda || !program
        } else {
            // Wildcat Strike: 6 credits, or 4 cards. Cards are worth less to a
            // Runner who has many or cannot afford them.
            opponent.hand_size >= 3 || opponent.credits < 4
        };
        self.offered(Choice::Option(usize::from(second)))
    }

    /// Finds money if there is little, otherwise something to score with, or
    /// the most expensive thing.
    fn search(&self) -> Option<Choice> {
        let wanted: &[&str] = if self.credits() < 10 {
            &["hedge_fund"]
        } else {
            &["government_subsidy", "seamless_launch"]
        };
        let copies = |name: &&str| {
            let mut cards = self.view.own.searching.iter().filter(|c| c.def.id == *name);
            cards.find_map(|card| self.offered(Choice::Target(card.id)))
        };
        wanted.iter().find_map(copies).or_else(|| self.target())
    }

    /// Discards what it can best do without. Agendas go last: Archives is the
    /// easiest place to steal from.
    fn discard(&self) -> Option<Choice> {
        let keep = |choice: &Choice| {
            let Choice::Discard(id) = choice else {
                return 0;
            };
            match self.def(*id).map(|def| def.card_type) {
                Some(CardType::Agenda { .. }) => 4,
                Some(CardType::Ice { .. }) => 3,
                Some(CardType::Operation) => 2,
                _ => 1,
            }
        };
        self.options.iter().copied().min_by_key(keep)
    }

    /// An agenda if there is one, otherwise whatever is worth most.
    fn target(&self) -> Option<Choice> {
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

const fn is_agenda(def: &CardDef) -> bool {
    matches!(def.card_type, CardType::Agenda { .. })
}

fn holds(server: &ServerView, id: ObjectId) -> bool {
    let mut cards = server.ice.iter().chain(&server.root);
    cards.any(|card| card.card.id == id)
}
