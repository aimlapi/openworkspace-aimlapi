//! What goes away: whether a folder goes whole, and whether the person is asked before.

use super::{Act, FEW, MANY, Planner};
use crate::{
    decide::Do,
    files,
    known::{Agreed, Kind, TOP},
    names,
    remote::{Entry, Id, Sort},
    report::{Question, Why},
    tree::{Inner, Node},
    view::Where,
};
use std::collections::HashSet;

/// Whether a folder can go with everything in it.
enum Clear {
    Yes {
        with: Vec<Id>,
        files: usize,
    },
    /// Something in it is still being found out, or on its way.
    NotYet,
    /// Something in it stays.
    No,
}

impl<'a> Planner<'a, '_> {
    /// What is gone on one side and unchanged on the other goes there too, the folders whole.
    pub(super) fn gone(&mut self) {
        let facts = self.facts;
        let mut entries: Vec<&Agreed> = facts.known.values().collect();
        entries.sort_unstable_by(|one, other| one.id.cmp(&other.id));
        let filled: HashSet<&str> = entries.iter().map(|entry| entry.parent.as_str()).collect();
        let (mut here, mut there) = (vec![], vec![]);
        for entry in &entries {
            if (facts.busy)(&entry.id) {
                continue;
            }
            let id = entry.id.as_str();
            if entry.sort != Kind::Folder {
                let one = (id, vec![entry.id.clone()], 1);
                match self.done.get(id) {
                    Some(Some(Do::TrashHere)) => here.push(one),
                    Some(Some(Do::TrashThere)) => there.push(one),
                    _ => {}
                }
                continue;
            }
            match (self.node(id), facts.view.find(id)) {
                (Some(_), Where::In(..)) => {}
                (Some((at, node)), gone) => match self.clear_here(at) {
                    Clear::Yes { with, files } => here.push((id, with, files)),
                    Clear::NotYet => {}
                    Clear::No if matches!(gone, Where::Away(_)) => {}
                    // A folder of Drive that is gone cannot be made again by this computer.
                    Clear::No if entry.parent == TOP => {
                        self.trouble(node.path.clone(), Some(id), Why::PlaceGone);
                    }
                    // What stays makes it a new folder, once everything in it that goes is gone.
                    Clear::No if filled.contains(id) => {}
                    Clear::No => self.plan.acts.push(Act::Forget { id: id.into() }),
                },
                (None, Where::In(now, parent)) => {
                    if facts.found.hidden.contains(id) || !facts.unread.is_empty() {
                        continue;
                    }
                    if let Some(wake) = self.patience.missed(&entry.id, facts.now) {
                        self.wake(wake);
                        continue;
                    }
                    match self.clear_there(now) {
                        Clear::Yes { with, files } => there.push((id, with, files)),
                        Clear::NotYet => {}
                        // Under its name in Drive it is none that could be here.
                        Clear::No if self.passes_over(now) => {
                            if !filled.contains(id) {
                                self.plan.acts.push(Act::Forget { id: id.into() });
                            }
                        }
                        Clear::No => self.folder_here(now, parent),
                    }
                }
                (None, _) => {
                    // What was in it may be somewhere else here, and is settled first.
                    if !filled.contains(id) {
                        self.plan.acts.push(Act::Forget { id: id.into() });
                    }
                }
            }
        }
        self.go(there, true);
        if self.plan.question.is_none() {
            self.go(here, false);
        }
    }

    /// Plans the removal of what is `gone`, or asks first.
    fn go(&mut self, gone: Vec<(&str, Vec<Id>, usize)>, from_drive: bool) {
        // What goes with a folder goes once.
        let whole: HashSet<&Id> = gone
            .iter()
            .flat_map(|(id, with, _)| with.iter().filter(move |other| other != id))
            .collect();
        let tops: Vec<_> = gone
            .iter()
            .filter(|(id, ..)| !whole.contains(&(*id).to_owned()))
            .collect();
        let unasked = tops.iter().flat_map(|(_, with, _)| with).filter(|id| {
            !self.facts.agreed_to_go.contains(*id) && self.facts.known[*id].sort != Kind::Folder
        });
        let unasked: Vec<&Id> = unasked.collect();
        if from_drive && let Some((question, of_it)) = self.behind_link(&unasked) {
            // The folders too, so that an answer is about all of it.
            let asked = tops
                .iter()
                .filter(|(_, with, _)| with.iter().any(|id| of_it.contains(id)))
                .flat_map(|(_, with, _)| with.iter().cloned());
            self.plan.asked = asked.collect();
            self.plan.question = Some(question);
            return;
        }
        let files = self.facts.known.values();
        let all = files.filter(|entry| entry.sort != Kind::Folder).count();
        let count = unasked.len();
        if count > MANY || (count > FEW && count * 2 > all) {
            let mut some: Vec<Inner> = unasked.iter().map(|id| self.path_of(id)).collect();
            some.sort_unstable();
            some.truncate(5);
            self.plan.question = Some(if from_drive {
                Question::ManyGoneHere { files: count, some }
            } else {
                Question::ManyGoneThere { files: count, some }
            });
            let asked = tops.iter().flat_map(|(_, with, _)| with.iter().cloned());
            self.plan.asked = asked.collect();
            return;
        }
        for (id, with, files) in tops {
            let (id, with, files) = ((*id).to_owned(), with.clone(), *files);
            self.plan.acts.push(if from_drive {
                Act::TrashThere { id, with, files }
            } else {
                Act::TrashHere { id, with, files }
            });
        }
    }

    /// The question about the first link, or other disk, that is where some of these files were, and which ones.
    fn behind_link<'b>(&self, gone: &[&'b Id]) -> Option<(Question, HashSet<&'b Id>)> {
        let links = self.facts.nodes.all.iter();
        let links: Vec<&Node> = links.filter(|node| node.seen.kind.is_passed()).collect();
        let behind = gone.iter().copied();
        let behind = behind.filter_map(|id| Some((self.link_over(id, &links)?, id)));
        let behind: Vec<(Inner, &Id)> = behind.collect();
        let path = behind.iter().map(|(path, _)| path).min()?.clone();
        let of_it = behind.iter().filter(|(other, _)| *other == path);
        let of_it: HashSet<&Id> = of_it.map(|(_, id)| *id).collect();
        let files = of_it.len();
        Some((Question::LinkHere { path, files }, of_it))
    }

    /// The path of the one of these links, or other disks, that is where a missing entry or a folder it was in had its
    /// place.
    fn link_over(&self, id: &str, links: &[&Node]) -> Option<Inner> {
        let entry = self.facts.known.get(id)?;
        let folder = match entry.parent.as_str() {
            TOP => None,
            parent => match self.node(parent) {
                Some((at, _)) => Some(at),
                None => return self.link_over(parent, links),
            },
        };
        let key = |name: &str| names::key(name, self.facts.system);
        let mut there = links.iter().filter(|node| node.parent == folder);
        let there = there.find(|node| key(&node.name) == key(&entry.here));
        there.map(|node| node.path.clone())
    }

    /// Whether everything in a folder here can go to the trash with it.
    fn clear_here(&self, folder: usize) -> Clear {
        let facts = self.facts;
        let mut with = vec![];
        let (mut files, mut not_yet) = (0, false);
        let mut waiting = vec![folder];
        while let Some(at) = waiting.pop() {
            let node = &facts.nodes.all[at];
            if facts.unread.contains(&node.path) {
                not_yet = true;
                continue;
            }
            // Links and what the system left are nobody's work, and the trash keeps them.
            if node.over || node.seen.kind.is_passed() {
                continue;
            }
            let Some(id) = facts.found.id_of.get(&at) else {
                return Clear::No;
            };
            if node.seen.kind == files::Kind::Folder {
                if !matches!(facts.view.find(id), Where::Gone | Where::Away(_)) {
                    not_yet = true;
                }
                waiting.extend(facts.nodes.of(Some(at)));
            } else {
                match self.done.get(id.as_str()) {
                    Some(Some(Do::TrashHere)) => files += 1,
                    Some(Some(Do::Release | Do::StepAside)) => return Clear::No,
                    _ => not_yet = true,
                }
            }
            with.push(id.clone());
        }
        if not_yet {
            Clear::NotYet
        } else {
            Clear::Yes { with, files }
        }
    }

    /// Whether everything in a folder of Drive was here and is gone, so that the folder itself can go.
    fn clear_there(&self, folder: &'a Entry) -> Clear {
        let facts = self.facts;
        if !folder.rights.trash || folder.rights.locked {
            return Clear::No;
        }
        let mut with = vec![];
        let (mut files, mut not_yet) = (0, false);
        let mut waiting = vec![folder];
        while let Some(entry) = waiting.pop() {
            if self.wanted.contains(&entry.id) {
                return Clear::No;
            }
            let is_here = self.node(&entry.id).is_some();
            if entry.kept_there.is_some() || !(is_here || facts.known.contains_key(&entry.id)) {
                // Something the person never had in it.
                return Clear::No;
            }
            if is_here {
                // They moved it out before, or it has yet to come in.
                not_yet = true;
                continue;
            }
            if entry.sort == Sort::Folder {
                waiting.extend(facts.view.of(&entry.id));
            } else {
                match self.done.get(entry.id.as_str()) {
                    Some(Some(Do::TrashThere)) => files += 1,
                    Some(Some(_)) => return Clear::No,
                    _ => not_yet = true,
                }
            }
            with.push(entry.id.clone());
        }
        if not_yet {
            Clear::NotYet
        } else {
            Clear::Yes { with, files }
        }
    }
}
