//! The groups of a document: which typed edits are one undo, which blocks went by one, and in what order they are
//! undone.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use crate::workspace::{ChangeNumber, FilePath, Refusal, SessionNumber};

use super::block::BlockNumber;
use super::moving::Moved;
use super::own_changes::BlockBytes;
use super::refusal::DocumentsRefusal;

/// How many groups a document keeps. The oldest is dropped when one more is made.
const KEPT_GROUPS: usize = 1_024;

/// The number of a group, from 1 in each document. It is never used twice there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupNumber(pub u64);

impl GroupNumber {
    /// The number of a document's first group.
    pub const FIRST: GroupNumber = GroupNumber(1);

    fn next(self) -> GroupNumber {
        GroupNumber(self.0 + 1)
    }
}

impl fmt::Display for GroupNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// Which group typed edits go into. All that is typed from `i` to Escape is one undo: the first key
/// makes a new group, and the others name the number it was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InGroup {
    New,
    Numbered(GroupNumber),
}

/// The way the newest group is turned: undone, or made again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Undo,
    Redo,
}

impl Way {
    /// The refusal when no group is left to turn this way.
    pub fn nothing_left(self) -> DocumentsRefusal {
        match self {
            Way::Undo => DocumentsRefusal::NothingToUndo,
            Way::Redo => DocumentsRefusal::NothingToRedo,
        }
    }
}

/// One change to a file that was typed in the document, or that undid or redid what was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedChange {
    pub file: FilePath,
    pub number: ChangeNumber,
    /// The bytes that each block of the file had just before the change. When the change is taken back,
    /// they say which block a text that comes back belongs to, while that block is there. Each part of a block
    /// that was divided since is here with the bytes that the whole of it had.
    pub held_before: Vec<BlockBytes>,
    /// The blocks that a person typed it in. An undo and a redo of it keep them, also once a finding took such a
    /// block out: they name the text where no block has it.
    pub typed_in: BTreeSet<BlockNumber>,
}

impl TypedChange {
    /// Whether `block` had bytes of the file before the change.
    fn names(&self, block: BlockNumber) -> bool {
        self.held_before.iter().any(|held| held.block == block)
    }

    /// Has each of `others` count as one that had the bytes which `block` had.
    fn name_beside(&mut self, block: BlockNumber, others: &[BlockNumber]) {
        let had = self.held_before.iter().find(|held| held.block == block);
        let Some(bytes) = had.map(|held| held.bytes.clone()) else {
            return;
        };
        let held_too = others.iter().map(|other| BlockBytes {
            block: *other,
            bytes: bytes.clone(),
        });
        self.held_before.extend(held_too);
    }
}

/// What is undone and redone together: typed edits, the blocks that a person took out at once, a definition that went, or
/// a block that they made, or what an agent did to the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub number: GroupNumber,
    pub step: Step,
    /// In the order they were made. They are shared between copies of a document, as a long stretch
    /// of typing has thousands.
    pub changes: Vec<Arc<TypedChange>>,
    /// The blocks that it shows and takes out as it is turned. None for a group of typed edits.
    pub away: BlocksAway,
}

/// What a person, or an agent, did to make a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// They typed. Only such a group is added to.
    Typed,
    /// They took a block out with `space x`, or all of them with `space X`.
    TookOut,
    /// They deleted a definition with `space d`, and the blocks that this left blank went with it.
    Deleted,
    /// They put text back in files, whichever blocks show it, as a reject of an agent's change does.
    PutBack,
    /// They made a block with a role, such as a text or a question.
    Made,
    /// They moved a block, with its whole exchange.
    Moved(Moved),
    /// They had the code shown that an agent had offered.
    ShowedOffered,
    /// Not a person but the agent of this session showed blocks, or took some out, in one call or more.
    ByAnAgent(SessionNumber),
}

/// The groups of a document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Groups {
    /// Those to undo, the newest last, at most [`KEPT_GROUPS`].
    made: Vec<Arc<Group>>,
    /// Those to redo, the one undone last at the end. Each holds the changes that undid it.
    undone: Vec<Arc<Group>>,
    /// Those among the undone that an undo passed over, as it would have turned nothing.
    passed_over: BTreeSet<GroupNumber>,
    /// The last number given out.
    last: Option<GroupNumber>,
    /// Which group the person was already told cannot be turned.
    refused_last: RefusedLast,
    /// The group of an agent that its next call joins: the one it made since a person last did something here.
    open_to_its_agent: Option<GroupNumber>,
}

/// The blocks that are away on each side of a group.
///
/// `space x` on block 2 makes a group with 2 in `once_made`: the undo shows it. If 2 is the `impl` and block 3, the
/// `now` inside it, was added since, 3 goes as 2 comes back. It is in `once_undone` then, and the redo shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlocksAway {
    /// Those that are away while the group is made.
    pub once_made: Vec<BlockNumber>,
    /// Those that are away while it is undone.
    pub once_undone: Vec<BlockNumber>,
    /// Those that the agent of the group brought, or the one that a person made. An undo takes them out.
    pub brought: Vec<BlockNumber>,
}

impl Group {
    /// Whether `block` is away on one of its sides, or had bytes before one of its changes.
    fn names(&self, block: BlockNumber) -> bool {
        self.away.names(block) || self.changes.iter().any(|change| change.names(block))
    }

    /// Names each of `others` wherever it names `block`.
    fn name_beside(&mut self, block: BlockNumber, others: &[BlockNumber]) {
        self.away = std::mem::take(&mut self.away).with_beside(block, others);
        let changes = self.changes.iter_mut();
        for change in changes.filter(|change| change.names(block)) {
            Arc::make_mut(change).name_beside(block, others);
        }
    }

    /// Whether an agent made it, and took out no block but its own.
    fn only_brought(&self) -> bool {
        matches!(self.step, Step::ByAnAgent(_)) && self.away.once_made.is_empty()
    }
}

impl BlocksAway {
    fn names(&self, block: BlockNumber) -> bool {
        let sides = [&self.once_made, &self.once_undone, &self.brought];
        sides.iter().any(|side| side.contains(&block))
    }

    /// This with `others` beside `block`, on each side that names it.
    fn with_beside(mut self, block: BlockNumber, others: &[BlockNumber]) -> BlocksAway {
        for side in [
            &mut self.once_made,
            &mut self.once_undone,
            &mut self.brought,
        ] {
            if side.contains(&block) {
                side.extend(others);
            }
        }
        self
    }

    /// This once the agent of the group brought the blocks `brought` too, and then took `out`. One that it had brought
    /// itself and takes out again is named no more: no undo and no redo shows it.
    fn with_more_of_the_agent(
        mut self,
        brought: Vec<BlockNumber>,
        out: Vec<BlockNumber>,
    ) -> BlocksAway {
        self.brought.extend(brought);
        let (its_own, of_others): (Vec<_>, Vec<_>) = out
            .into_iter()
            .partition(|block| self.brought.contains(block));
        self.brought.retain(|block| !its_own.contains(block));
        self.once_made.extend(of_others);
        self
    }

    fn is_empty(&self) -> bool {
        self.once_made.is_empty() && self.once_undone.is_empty() && self.brought.is_empty()
    }
}

impl Groups {
    /// The number of the group that `asked` names: the next one for a new group. Only the newest that a person
    /// made can be added to: any other number is refused as `GroupClosed`, and so is that of a
    /// group that was undone, or that took a block out.
    pub fn number_for(&self, asked: InGroup) -> Result<GroupNumber, DocumentsRefusal> {
        match asked {
            InGroup::New => Ok(self.next_number()),
            InGroup::Numbered(group) if self.can_be_added_to(group) => Ok(group),
            InGroup::Numbered(group) => Err(DocumentsRefusal::GroupClosed { group }),
        }
    }

    fn next_number(&self) -> GroupNumber {
        self.last.map_or(GroupNumber::FIRST, GroupNumber::next)
    }

    fn can_be_added_to(&self, number: GroupNumber) -> bool {
        self.place_of_one_to_add_to(number).is_some()
    }

    /// Where the group `number` is among those made, if more may be typed in it: it is the newest, but for those in
    /// which agents only brought blocks, as a person who types did nothing else.
    ///
    /// An agent that took a block out closes it. That block may have what was typed, and an undo is not to change it
    /// before the undo of the agent's step shows it.
    fn place_of_one_to_add_to(&self, number: GroupNumber) -> Option<usize> {
        let at = self.made.iter().rposition(|group| !group.only_brought())?;
        let newest = &self.made[at];
        (newest.number == number && newest.step == Step::Typed).then_some(at)
    }

    /// The groups once `changes` were typed in the group `number`, which `number_for` gave. Those
    /// undone are forgotten: what is typed now takes their place. With no changes nothing was typed, and
    /// the groups stay as they are. The group is the newest from then on, also where an agent made one since.
    pub fn typed(mut self, number: GroupNumber, changes: Vec<TypedChange>) -> Groups {
        if changes.is_empty() {
            return self;
        }
        let changes = changes.into_iter().map(Arc::new);
        if let Some(at) = self.place_of_one_to_add_to(number) {
            let mut added_to = self.made.remove(at);
            Arc::make_mut(&mut added_to).changes.extend(changes);
            self.made.push(added_to);
            return self.with_nothing_undone();
        }
        self.with_one_more(Group {
            number,
            step: Step::Typed,
            changes: changes.collect(),
            away: BlocksAway::default(),
        })
    }

    /// The groups once a person took `blocks` out. That is a group of its own, with no change to a file, and nothing is
    /// added to it. Those undone are forgotten, as by typing.
    pub fn took_out(self, blocks: Vec<BlockNumber>) -> Groups {
        let number = self.next_number();
        self.with_one_more(Group {
            number,
            step: Step::TookOut,
            changes: Vec::new(),
            away: BlocksAway {
                once_made: blocks,
                ..BlocksAway::default()
            },
        })
    }

    /// The groups once `block` was made with a role, and the blocks `went` made way for it. That is a group of its own, as
    /// `took_out` makes one. An undo takes the block out and shows those again.
    pub fn made_a_block(self, block: BlockNumber, went: Vec<BlockNumber>) -> Groups {
        let number = self.next_number();
        self.with_one_more(Group {
            number,
            step: Step::Made,
            changes: Vec::new(),
            away: BlocksAway {
                once_made: went,
                brought: vec![block],
                ..BlocksAway::default()
            },
        })
    }

    /// The groups once a person moved a block, with its whole exchange. That is a step too, and it holds no edit: the undo
    /// puts it back.
    pub fn moved_a_block(self, moved: Moved) -> Groups {
        let number = self.next_number();
        self.with_one_more(Group {
            number,
            step: Step::Moved(moved),
            changes: Vec::new(),
            away: BlocksAway::default(),
        })
    }

    /// The groups once a person had the blocks `brought` shown that an agent had offered, and the blocks `went` made way for
    /// them. An undo takes out the one and shows the other again.
    pub fn showed_offered(self, brought: Vec<BlockNumber>, went: Vec<BlockNumber>) -> Groups {
        let number = self.next_number();
        self.with_one_more(Group {
            number,
            step: Step::ShowedOffered,
            changes: Vec::new(),
            away: BlocksAway {
                once_made: went,
                brought,
                ..BlocksAway::default()
            },
        })
    }

    /// The groups once the agent of `session` brought the blocks `brought`, and took `out`, in one call. Where this agent
    /// made the newest group since a person last did something, the call joins it: one undo takes back all of that. Else
    /// it is a group of its own.
    ///
    /// It takes nothing from the person: nothing that was undone is forgotten, and the group that they type in stays open,
    /// but where a block of others went (see `place_of_one_to_add_to`).
    /// A group that is left with no block is none.
    pub fn changed_by_an_agent(
        mut self,
        session: SessionNumber,
        brought: Vec<BlockNumber>,
        out: Vec<BlockNumber>,
    ) -> Groups {
        let step = Step::ByAnAgent(session);
        let open = self.open_to_its_agent;
        let is_joined = |newest: &Group| newest.step == step && Some(newest.number) == open;
        let goes_on = self.made.pop_if(|newest| is_joined(newest));
        let (number, before) = goes_on.map_or_else(
            || (self.next_number(), BlocksAway::default()),
            |newest| (newest.number, newest.away.clone()),
        );
        let away = before.with_more_of_the_agent(brought, out);
        if away.is_empty() {
            return self;
        }
        let with_it = self.with_a_newest(Group {
            number,
            step,
            changes: Vec::new(),
            away,
        });
        Groups {
            open_to_its_agent: Some(number),
            ..with_it
        }
    }

    /// The groups once a person did something here that is no group: they added a block, or saved. What an agent does
    /// next is a step of its own, as the person has seen by then what it did before.
    pub fn closed_to_agents(self) -> Groups {
        Groups {
            open_to_its_agent: None,
            ..self
        }
    }

    /// No group at all. The next one has the next number all the same, as a window may still know the last.
    pub fn forgotten(self) -> Groups {
        Groups {
            last: self.last,
            ..Groups::default()
        }
    }

    /// The groups once a person deleted a definition by `changes`, and the number of the new group. The blocks `away`
    /// went with it. That is a group of its own, as `took_out` makes one.
    pub fn deleted(self, changes: Vec<TypedChange>, away: BlocksAway) -> (Groups, GroupNumber) {
        self.with_one_closed(Step::Deleted, changes, away)
    }

    /// The groups once a person put text back in files by `changes`, and the number of the new group, to which nothing
    /// is added either. With no changes nothing was put back, and the groups stay as they are.
    pub fn put_back(self, changes: Vec<TypedChange>) -> (Groups, GroupNumber) {
        if changes.is_empty() {
            let number = self.next_number();
            return (self, number);
        }
        self.with_one_closed(Step::PutBack, changes, BlocksAway::default())
    }

    fn with_one_closed(
        self,
        step: Step,
        changes: Vec<TypedChange>,
        away: BlocksAway,
    ) -> (Groups, GroupNumber) {
        let number = self.next_number();
        let with_it = self.with_one_more(Group {
            number,
            step,
            changes: changes.into_iter().map(Arc::new).collect(),
            away,
        });
        (with_it, number)
    }

    /// The groups with `group`, which a person made. Those undone are forgotten.
    fn with_one_more(self, group: Group) -> Groups {
        self.with_a_newest(group).with_nothing_undone()
    }

    fn with_a_newest(mut self, group: Group) -> Groups {
        self.last = self.last.max(Some(group.number));
        self.made.push(Arc::new(group));
        let too_many = self.made.len().saturating_sub(KEPT_GROUPS);
        self.made.drain(..too_many);
        self
    }

    fn with_nothing_undone(self) -> Groups {
        Groups {
            undone: Vec::new(),
            passed_over: BTreeSet::new(),
            refused_last: RefusedLast::default(),
            ..self.closed_to_agents()
        }
    }

    /// The group that is turned next that way.
    pub fn newest(&self, way: Way) -> Option<&Arc<Group>> {
        match way {
            Way::Undo => self.made.last(),
            Way::Redo => self.undone.last(),
        }
    }

    /// Whether a group has `block` away on one of its sides, so that an undo or a redo may show it again.
    pub fn names(&self, block: BlockNumber) -> bool {
        let mut groups = self.made.iter().chain(&self.undone);
        groups.any(|group| group.away.names(block))
    }

    /// The groups once a finding divided `block`, which is shown, and the parts `new` got numbers of their own. A
    /// group that names the block names them too: they go and come with it, and had each text that it had.
    ///
    /// Block 1, `b`, was taken out, an agent made `b` and `helper` of it, and the undo shows them as blocks 1 and 2.
    /// The redo takes out both.
    ///
    /// `later` was deleted from block 1, which had `now` and `other` too, and `other` is block 2 by now. Block 1 does
    /// not reach the place of `later` any more. Block 2 does, and `later` comes back in it.
    pub fn with_a_block_divided(mut self, block: BlockNumber, new: &[BlockNumber]) -> Groups {
        if new.is_empty() {
            return self;
        }
        let groups = self.made.iter_mut().chain(&mut self.undone);
        for group in groups.filter(|group| group.names(block)) {
            Arc::make_mut(group).name_beside(block, new);
        }
        self
    }

    /// The groups once the newest was turned that way, by `changes`. It is now the newest the other
    /// way, and holds those: taking them back turns it again. `away` are the blocks it has away from now on.
    pub fn turned(mut self, way: Way, changes: Vec<TypedChange>, away: BlocksAway) -> Groups {
        let (from, to) = self.both_sides(way);
        if let Some(turned) = from.pop() {
            to.push(Arc::new(Group {
                number: turned.number,
                step: turned.step,
                changes: changes.into_iter().map(Arc::new).collect(),
                away,
            }));
            self.passed_over.remove(&turned.number);
        }
        self.refused_last = RefusedLast::default();
        let groups = self.closed_to_agents();
        match way {
            Way::Undo => groups,
            Way::Redo => groups.with_those_passed_over_made(),
        }
    }

    /// The groups once a redo turned one, with those above it made too that the undo passed over on its way to it. Nothing
    /// is to be shown for them. But an undo finds them again, should their blocks be there by then.
    ///
    /// A person typed as group 1, and an agent brought a block as group 2. The block went for the whole file, and the undo
    /// passed over 2 and took 1 back. The redo of 1 has both made, in that order.
    fn with_those_passed_over_made(mut self) -> Groups {
        let passed_over = &mut self.passed_over;
        while let Some(along) = self
            .undone
            .pop_if(|newest| passed_over.remove(&newest.number))
        {
            self.made.push(along);
        }
        self
    }

    /// The groups with the newest passed over that way, as a turn of it would change nothing. It is the newest the other
    /// way then, so that a turn back passes over it too, and it is as it was.
    pub fn passing_over_the_newest(mut self, way: Way) -> Groups {
        if let Some(number) = self.newest(way).map(|group| group.number) {
            match way {
                Way::Undo => self.passed_over.insert(number),
                Way::Redo => self.passed_over.remove(&number),
            };
        }
        let (from, to) = self.both_sides(way);
        to.extend(from.pop());
        self
    }

    /// The groups that a turn that way takes the newest of, and those that it is the newest of afterward.
    fn both_sides(&mut self, way: Way) -> (&mut Vec<Arc<Group>>, &mut Vec<Arc<Group>>) {
        match way {
            Way::Undo => (&mut self.made, &mut self.undone),
            Way::Redo => (&mut self.undone, &mut self.made),
        }
    }

    /// The groups after the newest could not be turned that way.
    ///
    /// - It is forgotten when it cannot be, as it would be in the way of those before it: the file
    ///   no longer keeps one of its edits (`EditNotKept`), or is gone (`NoSuchFile`). A file that is
    ///   back before the group is turned has its edits still, and the group is then turned as ever.
    /// - Refused as `ChangedSince`, it stays the first time, and is remembered as the one refused last
    ///   that way. Refused so again, it is forgotten (see `refused_again`).
    /// - After any other refusal the groups stay as they are. That of a folder at the path is one: it is
    ///   the same for a file that is gone and for one held with unsaved edits, and an undo lost is worse
    ///   than one in the way.
    ///
    /// With groups 1 and 2 made and an agent's change in the way of 2, the first undo leaves both, and
    /// the second leaves group 1 alone, which is then tried.
    pub fn after_the_refusal(self, way: Way, refusal: &Refusal) -> Groups {
        match refusal {
            Refusal::EditNotKept { .. } | Refusal::NoSuchFile { .. } => {
                self.without_the_newest(way)
            }
            Refusal::ChangedSince { .. } if self.refused_again(way, refusal) => {
                self.without_the_newest(way)
            }
            Refusal::ChangedSince { .. } => self.remembering_the_newest_refused(way),
            _ => self,
        }
    }

    /// Whether `refusal`, which the newest just met that way, is `ChangedSince` for the second time in
    /// a row. Then the person was told why, and the group before it is to be tried. The first refusal
    /// no longer counts once something was typed, a group was turned either way, or a file was made or
    /// renamed (`without_edits_in`), or a block was taken out.
    pub fn refused_again(&self, way: Way, refusal: &Refusal) -> bool {
        let newest = self.newest(way).map(|group| group.number);
        matches!(refusal, Refusal::ChangedSince { .. })
            && newest.is_some()
            && self.refused_last.that_way(way) == newest
    }

    /// The groups with the newest that way forgotten.
    pub fn without_the_newest(mut self, way: Way) -> Groups {
        match way {
            Way::Undo => self.made.pop(),
            Way::Redo => self.undone.pop(),
        };
        self
    }

    fn remembering_the_newest_refused(mut self, way: Way) -> Groups {
        let newest = self.newest(way).map(|group| group.number);
        match way {
            Way::Undo => self.refused_last.undo = newest,
            Way::Redo => self.refused_last.redo = newest,
        }
        self
    }

    /// The groups without those that have an edit in `file`, made or undone. Each goes whole, as half a group taken
    /// back is not one undo.
    pub fn without_edits_in(mut self, file: &FilePath) -> Groups {
        let elsewhere =
            |group: &Arc<Group>| group.changes.iter().all(|change| change.file != *file);
        self.made.retain(elsewhere);
        self.undone.retain(elsewhere);
        self.refused_last = RefusedLast::default();
        self
    }
}

/// The group that was refused last as `ChangedSince`, each way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RefusedLast {
    undo: Option<GroupNumber>,
    redo: Option<GroupNumber>,
}

impl RefusedLast {
    fn that_way(self, way: Way) -> Option<GroupNumber> {
        match way {
            Way::Undo => self.undo,
            Way::Redo => self.redo,
        }
    }
}
