//! The panels to come (ide.md 6), as data: what each will do, the commands that do it today, its issue and its sketch. One
//! function draws them all, with `kit_shell::planned`. The name of a button, its key and its sentence are those of its
//! command ([`crate::table`]), and it is greyed where the entry of the menus is.

use craft_keymap::CommandRef;
use craft_menu::{Item, ItemKind};
use kit_shell::icon::Icon;
use kit_shell::planned::{self, Row, Sketch, Way};
use labcraft_engine::view::Published;
use serde_json::Value;

use crate::agents::Connected;
use crate::bars::icon_of;
use crate::pane::Pane;
use crate::{Ide, keys, panels, table};

/// A panel to come.
struct Planned {
    pane: Pane,
    will: &'static [&'static str],
    /// What does it today; empty when the buttons say it all.
    today: &'static str,
    /// The commands of the buttons.
    ways: &'static [Does],
    /// What it says in place of `today` where the window has none of these commands.
    without: &'static str,
    /// Its issue.
    link: &'static str,
    sketch: Sketch<'static>,
}

/// What a button of a panel to come does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    Runs(&'static str),
    /// It shows this panel.
    Shows(&'static str),
}

impl Does {
    fn command(self) -> CommandRef {
        match self {
            Does::Runs(id) => CommandRef::new(id),
            Does::Shows(panel) => keys::show_panel(panel),
        }
    }
}

const PLANNED: &[Planned] = &[
    Planned {
        pane: Pane::Search,
        will: &[
            "Find a name, a constant or a word of the documentation in the whole project.",
            "Find every use of a function, a type or a panel element.",
        ],
        today: "The field of the Palette finds a function by its name. Go to definition opens what the call selected calls.",
        ways: &[Does::Shows("palette"), Does::Runs(keys::DEFINITION)],
        without: "",
        link: "https://github.com/corail-labs/labcraft/issues/1039",
        sketch: Sketch {
            says: "a field to type in, over three lines found",
            rows: &[Row::Field("Find in the project"), Row::Value("voltage", 0.3), Row::Value("read_voltage", 0.22), Row::Value("limits", 0.36)],
        },
    },
    Planned {
        pane: Pane::Build,
        will: &["Make a program that starts without LabCraft.", "Keep a list of targets: each says where the program runs."],
        today: "Open the front panel in a window of its own: the person who runs the bench sees the panel, and nothing else.",
        ways: &[Does::Runs("view.operator_window")],
        without: "",
        link: "https://github.com/corail-labs/labcraft/issues/932",
        sketch: Sketch {
            says: "a list of three targets, a bench PC, a Linux box and an embedded board",
            rows: &[
                Row::Card { name: "Bench PC", detail: "Windows · soak_bench.exe", there: true },
                Row::Card { name: "Linux box", detail: "Linux · soak_bench", there: false },
                Row::Card { name: "Embedded board", detail: "later", there: false },
            ],
        },
    },
    Planned {
        pane: Pane::Debug,
        will: &["Stop a run at a node, then go on step by step.", "Watch a value while the program runs."],
        today: "",
        ways: &[Does::Runs(keys::VALUES), Does::Runs("view.open_trace")],
        without: "",
        link: "https://github.com/corail-labs/labcraft/issues/933",
        sketch: Sketch {
            says: "three values watched, each with a red dot",
            rows: &[Row::Value("raw", 0.14), Row::Value("voltage", 0.18), Row::Value("in_range", 0.1)],
        },
    },
    Planned {
        pane: Pane::Agent,
        will: &["Talk with an AI agent here, in the window.", "See what it changes on the diagram, and undo it."],
        today: "An agent such as Claude Code or Codex can already read and edit this project, beside you, from its own window.",
        ways: &[Does::Runs(keys::CONNECT_AGENT)],
        without: "An agent such as Claude Code or Codex can already read and edit a project, beside you, from its own window: connect it from \
                  the LabCraft app of your computer.",
        link: "https://github.com/corail-labs/labcraft/issues/788",
        sketch: Sketch {
            says: "a question, its answer, and a field to ask the next one",
            rows: &[Row::Said(0.6), Row::Line(0.8), Row::Line(0.68), Row::Line(0.48), Row::Field("Ask an agent…")],
        },
    },
];

/// What the panel to come of `pane` will do, for its help; empty for a panel that is there.
pub(crate) fn will(pane: &Pane) -> &'static [&'static str] {
    PLANNED.iter().find(|planned| planned.pane == *pane).map_or(&[], |planned| planned.will)
}

/// The icon of a button that has one.
fn icon(does: Does) -> Option<Icon> {
    (does == Does::Runs("view.operator_window")).then_some(Icon::DetachedMode)
}

/// Who works on the project now, for the panel `Agent`; none when nobody does.
fn at_work(connected: &[Connected]) -> Option<String> {
    let names: Vec<&str> = connected.iter().filter(|agent| agent.policy.is_some()).map(|agent| agent.signed.as_str()).collect();
    match names.as_slice() {
        [] => None,
        [one] => Some(format!("{one} is connected: it works on this project beside you, from its own window.")),
        many => Some(format!("{} are connected: they work on this project beside you, from their own windows.", many.join(", "))),
    }
}

impl Ide {
    /// Why the command of a button does nothing now, and whether what it turns on is on: as its entry in the menus says.
    fn state_of(&self, items: &[&Item], command: &CommandRef, view: &Published) -> (Option<String>, Option<bool>) {
        if command.id == keys::DEFINITION {
            return (self.definition(view).err(), None);
        }
        let Some(item) = items.iter().find(|item| item.command == *command) else { return (None, None) };
        let refused = (!item.enabled).then(|| match command.id.as_str() {
            keys::CONNECT_AGENT => "Its window is open already".to_owned(),
            _ => "Open a function first".to_owned(),
        });
        let on = match item.kind {
            ItemKind::Check(on) => Some(on),
            _ => None,
        };
        (refused, on)
    }

    /// Draws the panel to come of `pane`.
    pub(crate) fn planned_panel(&mut self, ui: &mut egui::Ui, pane: &Pane, view: &Published) -> Option<panels::Asked> {
        let shown = PLANNED.iter().find(|planned| planned.pane == *pane)?;
        let offers = self.offers(self.target(view), view);
        let commands: Vec<(Does, CommandRef)> =
            shown.ways.iter().map(|does| (*does, does.command())).filter(|(_, command)| offers.has(command)).collect();
        let items = self.menu_bar.items();
        let states: Vec<_> =
            commands.iter().map(|(_, command)| (self.state_of(&items, command, view), keys::key_of(&self.keymap, command))).collect();
        let working = at_work(&self.agent_view.connected).filter(|_| *pane == Pane::Agent);
        let mut ways = Vec::new();
        if working.is_some() {
            let says = "Change what an agent may do, or disconnect it";
            ways.push(Way { icon: None, name: "Agents connected…", key: None, says, on: None, refused: None });
        }
        let first = ways.len();
        for ((does, command), ((refused, on), key)) in commands.iter().zip(&states) {
            let (name, says) = table::said(command);
            ways.push(Way { icon: icon(*does), name, key: key.as_deref(), says, on: *on, refused: refused.as_deref() });
        }
        let today = if commands.is_empty() { shown.without } else { shown.today };
        let title = pane.title();
        let asked = planned::show(
            ui,
            &planned::Planned {
                icon: icon_of(pane),
                name: &title,
                will: shown.will,
                today: working.as_deref().unwrap_or(today),
                ways: &ways,
                link: shown.link,
                sketch: &shown.sketch,
            },
        )?;
        match asked {
            planned::Asked::Follow => Some(panels::Asked::Link(shown.link.to_owned())),
            planned::Asked::Way(at, below) if at < first => {
                self.agent_view.pill.toggle(below);
                None
            }
            planned::Asked::Way(at, _) => match commands.get(at - first)?.0 {
                Does::Runs(id) => Some(panels::Asked::Command(id.to_owned(), Value::Null)),
                Does::Shows(panel) => Pane::panel(panel).map(panels::Asked::Reveal),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::Policy;

    /// ide.md 6: no date, no milestone and no code name; whole sentences; a button is a command that the window has.
    #[test]
    fn a_panel_to_come_promises_no_date_and_its_buttons_are_commands() {
        for planned in PLANNED {
            let name = planned.pane.panel_name().expect("a view");
            let (_, says) = table::said(&keys::show_panel(name));
            assert!(says.starts_with("Planned: "), "{name}: {says}");
            for text in planned.will.iter().chain([&planned.today, &planned.without]).filter(|text| !text.is_empty()) {
                assert!(text.ends_with('.') && !text.contains("0.") && !text.contains(['#', '(']), "{name}: {text}");
                assert!(
                    !text.split_whitespace().any(|word| word.strip_prefix('M').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))),
                    "{text}"
                );
            }
            for does in planned.ways {
                assert_ne!(table::said(&does.command()), ("", ""), "{does:?}");
            }
        }
        let issues: Vec<_> = PLANNED.iter().map(|planned| (planned.pane.title(), planned.link.rsplit('/').next().unwrap())).collect();
        let expected = [("Search", "1039"), ("Build", "932"), ("Debug", "933"), ("Agent", "788")];
        assert_eq!(issues, expected.map(|(name, issue)| (name.to_owned(), issue)));
    }

    #[test]
    fn the_agents_at_work_are_those_accepted() {
        let agent = |signed: &str, policy| Connected { id: 1, client: signed.to_owned(), signed: signed.to_owned(), project: String::new(), policy };
        assert_eq!(at_work(&[]), None);
        assert_eq!(at_work(&[agent("claude", None)]), None);
        assert!(at_work(&[agent("claude", Some(Policy::Ask)), agent("codex", None)]).unwrap().starts_with("claude is connected"));
        assert!(at_work(&[agent("claude", Some(Policy::Ask)), agent("codex", Some(Policy::All))]).unwrap().starts_with("claude, codex are"));
    }
}
