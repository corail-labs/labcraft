//! The context menu of a wire (notation 2.4, 2.6, 2.7): "Arrange this wire" on one routed by hand, "Take a field" on a
//! wire of a struct, and the branches that a right-click can take away alone, "Remove this branch" (#758).

use egui::{Pos2, Response};
use labcraft_diagram::{BranchOf, Drawing};
use labcraft_types::WireName;

use crate::{Intent, Selection};

/// More branches than this on a trunk go in a submenu, "Remove a branch ▸" (decision of the owner, 2026-12-18).
const FLAT_BRANCHES: usize = 5;

/// What the menu of the wire right-clicked offers, worked out where the pointer was.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WireMenu {
    /// The group of the wire in the drawing.
    pub group: usize,
    /// The wires of the value that the file routes, as `layout.arrange` names them: "Arrange this wire" when there is one.
    routed: Vec<WireName>,
    /// The branches that run along the point right-clicked, each one that `wire.disconnect` takes: one alone is "Remove
    /// this branch".
    branches: Vec<BranchOf>,
}

impl WireMenu {
    /// The menu of the wire of `group` right-clicked at `at`, within `reach`, both in units; none when it offers nothing.
    /// `bare`: nothing that a click takes first is there, a terminal or a node, whose menu stays theirs; else no branch.
    /// A wire of one branch offers none either ([`labcraft_diagram::WireOf::branches_at`]). `fields`: it offers "Take a
    /// field" (notation 2.7).
    pub(crate) fn at(drawing: &Drawing, group: usize, at: Pos2, reach: f32, bare: bool, fields: bool) -> Option<WireMenu> {
        let wire = drawing.groups.get(group)?.wire.as_ref()?;
        let routed: Vec<WireName> = crate::routed(drawing, group).into_iter().map(WireName::new).collect();
        let hundredths = |unit: f32| (unit * 100.0).round() as i64;
        let branches: Vec<BranchOf> = match bare {
            true => wire.branches_at((hundredths(at.x), hundredths(at.y)), hundredths(reach)).into_iter().cloned().collect(),
            false => Vec::new(),
        };
        let menu = WireMenu { group, routed, branches };
        (fields || !menu.routed.is_empty() || !menu.branches.is_empty()).then_some(menu)
    }

    /// Shows the menu on `response`, `more` after "Arrange this wire", and gives what was chosen.
    pub(crate) fn show(&self, response: &Response, mut more: impl FnMut(&mut egui::Ui)) -> Option<Intent> {
        let mut chosen = None;
        response.context_menu(|ui| {
            if !self.routed.is_empty() && ui.button("Arrange this wire").clicked() {
                chosen = Some(Intent::Arrange(Selection { wires: self.routed.clone(), ..Selection::default() }));
                ui.close();
            }
            more(ui);
            let mut entry = |ui: &mut egui::Ui, label: String, branch: &BranchOf| {
                if ui.button(label).clicked() {
                    chosen = Some(Intent::Disconnect(branch.wire.clone()));
                    ui.close();
                }
            };
            match self.branches.as_slice() {
                [branch] => entry(ui, "Remove this branch".to_owned(), branch),
                branches if branches.len() <= FLAT_BRANCHES => {
                    for branch in branches {
                        entry(ui, format!("Remove the branch to `{}`", branch.reader), branch);
                    }
                }
                branches => {
                    ui.menu_button("Remove a branch", |ui| {
                        for branch in branches {
                            entry(ui, format!("`{}`", branch.reader), branch);
                        }
                    });
                }
            }
        });
        chosen
    }
}
