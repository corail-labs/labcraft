//! The panels to come (ide.md 6), as data: what each will do, the commands that do it today, its issue and its sketch. One
//! function draws them all, with `kit_shell::planned`. The name of a button, its key and its sentence are those of its
//! command ([`crate::table`]), and it is greyed where the entry of the menus is.

use craft_keymap::CommandRef;
use craft_menu::{Item, ItemKind};
use kit_i18n::{en, tf, tl};
use kit_shell::icon::Icon;
use kit_shell::planned::{self, Row, Sketch, Way};
use labcraft_engine::view::Published;
use serde_json::Value;

use crate::agents::Connected;
use crate::bars::icon_of;
use crate::pane::Pane;
use crate::{Ide, keys, panels, table};

/// A panel to come. Its texts are in English.
struct Planned {
    pane: Pane,
    will: &'static [&'static str],
    /// What does it today; empty when the buttons say it all.
    today: &'static str,
    /// The commands of the buttons.
    ways: &'static [&'static str],
    /// What it says in place of `today` where the window has none of these commands.
    without: &'static str,
    /// Its issue.
    link: &'static str,
    sketch: Sketch<'static>,
}

const PLANNED: &[Planned] = &[
    Planned {
        pane: Pane::Build,
        will: &[en!("Make a program that starts without LabCraft."), en!("Keep a list of targets: each says where the program runs.")],
        today: en!("Open the front panel in a window of its own: the person who runs the bench sees the panel, and nothing else."),
        ways: &["view.operator_window"],
        without: "",
        link: "https://github.com/corail-labs/labcraft/issues/932",
        sketch: Sketch {
            says: en!("a list of three targets, a bench PC, a Linux box and an embedded board"),
            rows: &[
                Row::Card { name: en!("Bench PC"), detail: "Windows · soak_bench.exe", there: true },
                Row::Card { name: en!("Linux box"), detail: "Linux · soak_bench", there: false },
                Row::Card { name: en!("Embedded board"), detail: en!("later"), there: false },
            ],
        },
    },
    Planned {
        pane: Pane::Debug,
        will: &[en!("Stop a run at a node, then go on step by step."), en!("Watch a value while the program runs.")],
        today: "",
        ways: &[keys::VALUES, "view.open_trace"],
        without: "",
        link: "https://github.com/corail-labs/labcraft/issues/933",
        sketch: Sketch {
            says: en!("three values watched, each with a red dot"),
            rows: &[Row::Value("raw", 0.14), Row::Value("voltage", 0.18), Row::Value("in_range", 0.1)],
        },
    },
    Planned {
        pane: Pane::Agent,
        will: &[en!("Talk with an AI agent here, in the window."), en!("See what it changes on the diagram, and undo it.")],
        today: en!("An agent such as Claude Code or Codex can already read and edit this project, beside you, from its own window."),
        ways: &[keys::CONNECT_AGENT],
        without: en!("An agent such as Claude Code or Codex can already read and edit a project, beside you, from its own window: connect it from \
             the LabCraft app of your computer."),
        link: "https://github.com/corail-labs/labcraft/issues/788",
        sketch: Sketch {
            says: en!("a question, its answer, and a field to ask the next one"),
            rows: &[Row::Said(0.6), Row::Line(0.8), Row::Line(0.68), Row::Line(0.48), Row::Field(en!("Ask an agent…"))],
        },
    },
];

/// What the panel to come of `pane` will do, for its help, in English; empty for a panel that is there.
pub(crate) fn will(pane: &Pane) -> &'static [&'static str] {
    PLANNED.iter().find(|planned| planned.pane == *pane).map_or(&[], |planned| planned.will)
}

/// The icon of a button that has one.
fn icon(id: &str) -> Option<Icon> {
    (id == "view.operator_window").then_some(Icon::DetachedMode)
}

/// Who works on the project now, for the panel `Agent`; none when nobody does.
fn at_work(connected: &[Connected]) -> Option<String> {
    let names: Vec<&str> = connected.iter().filter(|agent| agent.policy.is_some()).map(|agent| agent.signed.as_str()).collect();
    match names.as_slice() {
        [] => None,
        [one] => Some(tf!("{agent} is connected: it works on this project beside you, from its own window.", agent = one)),
        many => Some(tf!("{agents} are connected: they work on this project beside you, from their own windows.", agents = many.join(", "))),
    }
}

impl Ide {
    /// Why the command of a button does nothing now, and whether what it turns on is on: as its entry in the menus says.
    fn state_of(&self, items: &[&Item], command: &CommandRef, view: &Published) -> (Option<String>, Option<bool>) {
        if command.id == keys::DEFINITION {
            return (self.definition(view).err().map(|why| why.to_string()), None);
        }
        let Some(item) = items.iter().find(|item| item.command == *command) else { return (None, None) };
        let refused = (!item.enabled).then(|| match command.id.as_str() {
            keys::CONNECT_AGENT => tl!("Its window is open already").to_owned(),
            // A function is shown: the reason is that of its button in the toolbar (#1451).
            "view.operator_window" => match self.target(view).function.as_deref() {
                Some(function) => crate::no_operator_window(view, function).map_or_else(|| tl!("Open a function first"), kit_i18n::text).to_owned(),
                None => tl!("Open a function first").to_owned(),
            },
            _ => tl!("Open a function first").to_owned(),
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
        let commands: Vec<(&str, CommandRef)> =
            shown.ways.iter().map(|id| (*id, CommandRef::new(*id))).filter(|(_, command)| offers.has(command)).collect();
        let items = self.menu_bar.items();
        let states: Vec<_> =
            commands.iter().map(|(_, command)| (self.state_of(&items, command, view), keys::key_of(&self.keymap, command))).collect();
        let working = at_work(&self.agent_view.connected).filter(|_| *pane == Pane::Agent);
        let mut ways = Vec::new();
        if working.is_some() {
            let says = tl!("Change what an agent may do, or disconnect it");
            ways.push(Way { icon: None, name: tl!("Agents connected…"), key: None, says, on: None, refused: None });
        }
        let first = ways.len();
        for ((id, command), ((refused, on), key)) in commands.iter().zip(&states) {
            let (name, says) = table::said(command);
            ways.push(Way { icon: icon(id), name, key: key.as_deref(), says, on: *on, refused: refused.as_deref() });
        }
        let today = kit_i18n::text(if commands.is_empty() { shown.without } else { shown.today });
        let title = pane.title();
        let will: Vec<&str> = shown.will.iter().map(|sentence| kit_i18n::text(sentence)).collect();
        let rows: Vec<Row<'_>> = shown
            .sketch
            .rows
            .iter()
            .map(|row| match *row {
                Row::Field(hint) => Row::Field(kit_i18n::text(hint)),
                Row::Card { name, detail, there } => Row::Card { name: kit_i18n::text(name), detail: kit_i18n::text(detail), there },
                other => other,
            })
            .collect();
        let sketch = Sketch { says: kit_i18n::text(shown.sketch.says), rows: &rows };
        let asked = planned::show(
            ui,
            &planned::Planned {
                icon: icon_of(pane),
                name: &title,
                will: &will,
                today: working.as_deref().unwrap_or(today),
                ways: &ways,
                link: shown.link,
                sketch: &sketch,
            },
        )?;
        match asked {
            planned::Asked::Follow => Some(panels::Asked::Link(shown.link.to_owned())),
            planned::Asked::Way(at, below) if at < first => {
                self.agent_view.pill.toggle(below);
                None
            }
            planned::Asked::Way(at, _) => {
                let (id, _) = commands.get(at - first)?;
                Some(panels::Asked::Command((*id).to_owned(), Value::Null))
            }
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
            for id in planned.ways {
                assert_ne!(table::said(&CommandRef::new(*id)), ("", ""), "{id}");
            }
        }
        let issues: Vec<_> = PLANNED.iter().map(|planned| (planned.pane.title(), planned.link.rsplit('/').next().unwrap())).collect();
        let expected = [("Build", "932"), ("Debug", "933"), ("Agent", "788")];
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
