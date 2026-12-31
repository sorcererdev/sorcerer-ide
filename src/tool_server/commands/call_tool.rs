//! The `call_tool` command of the tool server feature: calls one tool on behalf of a session,
//! as the one command or query of the workspace it stands for, with the session as the author, or as a search in the
//! list of the repository.

use serde_json::{Map, Value};

use crate::agents::Permission;
use crate::agents::queries::may_call::{MayCallRequest, may_call};
use crate::definitions::commands::wait_for_a_new_reading::wait_for_a_new_reading;
use crate::definitions::queries::find::{FindRequest, find};
use crate::definitions::{IgnoredFiles, What};
use crate::documents::BlockNumber;
use crate::tool_server::Tool;
use crate::tool_server::commands::call_buffer_tool::{
    AskedOfTheBuffer, CallBufferToolRequest, CodeToShow, call_buffer_tool,
};
use crate::tool_server::main::ToolServer;
use crate::tool_server::queries::tool_text::{
    ArgumentFault, Narrowing, ToolOutcome, ToolTextRequest, tool_text,
};
use crate::workspace::commands::create_file::{CreateFileRequest, create_file};
use crate::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use crate::workspace::commands::delete_node::{DeleteNodeRequest, delete_node};
use crate::workspace::commands::insert_node::{InsertNodeRequest, insert_node};
use crate::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use crate::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use crate::workspace::commands::save_file::{SaveFileRequest, save_file};
use crate::workspace::commands::wait_for_a_new_look::wait_for_a_new_look;
use crate::workspace::queries::nodes::{NodesRequest, nodes};
use crate::workspace::queries::read_node::{ReadNodeRequest, read_node};
use crate::workspace::queries::unsaved_files::{UnsavedFile, unsaved_files};
use crate::workspace::{
    Author, Beside, Event, FilePath, HeldNode, Refusal, SessionNumber, ShortForm,
};

/// What the caller asks `call_tool` to do: call `tool` with `arguments`, as session `session`.
#[derive(Debug, Clone, PartialEq)]
pub struct CallToolRequest {
    pub session: SessionNumber,
    pub tool: Tool,
    pub arguments: Map<String, Value>,
}

/// What the agent is told, and what the call did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolAnswer {
    /// The words the agent reads. When `refused`, they say what to do next.
    pub text: String,
    /// Whether the call was refused: not allowed, wrong arguments, or the workspace said no.
    /// The agent reads a refusal and goes on; it is not a failure of the server.
    pub refused: bool,
    /// The workspace's events, kept for the history; the agent is sent only the text. A replace,
    /// an insert or a node delete gives `FileChanged`, a new file `FileCreated`, a save that wrote
    /// the file `FileSaved`, a file delete `FileDeleted` and a rename `FileRenamed`.
    pub events: Vec<Event>,
}

/// The `call_tool` command: one tool called as one session, answered in words.
///
/// 1. Check that the session may call the tool.
/// 2. Check that the arguments are the tool's: no other, none missing, each of its type.
/// 3. Call the command or query of the workspace the tool stands for, with the session as the
///    author. `find` and `search` look in the list of the repository, after it was read once more.
/// 4. Put the outcome, or the refusal, in words.
///
/// Session 1 calling `replace_node` on `now` of `src/platform/adapters/fixed_clock.rs`, with
/// the id `106@5613ed51.76887934` and the commented `now` as the text, is answered "changed, not
/// saved. The node is now 106@82d8e9cc.89d5d34a", with one `FileChanged` by `session 1`. A
/// session opened without `replace_node` is answered "this session may not call
/// `replace_node`.", and `refused` is set.
pub fn call_tool(tool_server: &ToolServer, request: &CallToolRequest) -> ToolAnswer {
    let outcome = outcome_of(tool_server, request);
    ToolAnswer {
        text: tool_text(&ToolTextRequest { outcome: &outcome }),
        refused: outcome.is_refusal(),
        events: events_of(&outcome),
    }
}

fn outcome_of(tool_server: &ToolServer, request: &CallToolRequest) -> ToolOutcome {
    if !session_may_call(tool_server, request) {
        return ToolOutcome::NotAllowed(request.tool);
    }
    match checked_call(request) {
        Ok(call) => call.made_on(tool_server),
        Err(stopped) => stopped,
    }
}

fn session_may_call(tool_server: &ToolServer, request: &CallToolRequest) -> bool {
    let asked = MayCallRequest {
        session: request.session,
        tool: request.tool.name(),
    };
    may_call(&tool_server.agents, &asked) == Permission::Allowed
}

fn events_of(outcome: &ToolOutcome) -> Vec<Event> {
    match outcome {
        ToolOutcome::Replaced { events, .. } => events.clone(),
        ToolOutcome::Inserted { events, .. } => events.clone(),
        ToolOutcome::Deleted { events, .. } => events.clone(),
        ToolOutcome::Created { events, .. } => events.clone(),
        ToolOutcome::FileDeleted { events, .. } => events.clone(),
        ToolOutcome::Renamed { events, .. } => events.clone(),
        ToolOutcome::Saved { events, .. } => events.clone(),
        ToolOutcome::Found { .. }
        | ToolOutcome::Nodes { .. }
        | ToolOutcome::Read(_)
        | ToolOutcome::Unsaved(_)
        | ToolOutcome::Buffer(_)
        | ToolOutcome::NotAllowed(_)
        | ToolOutcome::Faulty(_)
        | ToolOutcome::Refused(_) => Vec::new(),
    }
}

// --- the arguments ---

/// A call whose arguments are checked: the request to make of the workspace, or of the list of the repository.
enum Call {
    /// What both `find` and `search` ask for.
    Find(FindRequest),
    Nodes(NodesRequest),
    ReadNode(ReadNodeRequest),
    ReplaceNode(ReplaceNodeRequest),
    InsertNode(InsertNodeRequest),
    DeleteNode(DeleteNodeRequest),
    CreateFile(CreateFileRequest),
    DeleteFile(DeleteFileRequest),
    RenameFile(RenameFileRequest),
    SaveFile {
        file: FilePath,
        author: Author,
    },
    UnsavedFiles,
    /// What the three tools of the person's buffer ask for.
    Buffer(CallBufferToolRequest),
}

/// The call the arguments make, or the outcome that stops it: a fault in the arguments, or the
/// refusal of a path that is not one.
fn checked_call(request: &CallToolRequest) -> Result<Call, ToolOutcome> {
    let given = Given {
        tool: request.tool,
        arguments: &request.arguments,
    };
    let author = Author::Session(request.session);
    let of_the_buffer = |asked| {
        Call::Buffer(CallBufferToolRequest {
            session: request.session,
            asked,
        })
    };
    given.refuse_any_unknown()?;
    Ok(match request.tool {
        Tool::Find => Call::Find(FindRequest {
            what: given.kind_to_find()?,
            typed: given.text("name")?,
            ignored: IgnoredFiles::LeftOut,
        }),
        Tool::Search => Call::Find(FindRequest {
            what: What::Lines,
            typed: given.text_on_one_line()?,
            ignored: IgnoredFiles::LeftOut,
        }),
        Tool::Nodes => Call::Nodes(NodesRequest {
            file: given.file()?,
            kind: given.optional_text("kind")?,
            lines: given.optional_lines()?,
        }),
        Tool::ReadNode => Call::ReadNode(ReadNodeRequest {
            file: given.file()?,
            node: given.node()?,
        }),
        Tool::ReplaceNode => Call::ReplaceNode(ReplaceNodeRequest {
            file: given.file()?,
            node: given.node()?,
            text: given.text("text")?,
            author,
        }),
        Tool::InsertNode => Call::InsertNode(InsertNodeRequest {
            file: given.file()?,
            beside: given.beside()?,
            text: given.text("text")?,
            author,
        }),
        Tool::DeleteNode => Call::DeleteNode(DeleteNodeRequest {
            file: given.file()?,
            node: given.node()?,
            author,
        }),
        Tool::DeleteFile => Call::DeleteFile(DeleteFileRequest {
            file: given.file()?,
            node: given.node()?,
            author,
        }),
        Tool::RenameFile => Call::RenameFile(RenameFileRequest {
            file: given.file()?,
            to: given.path("to")?,
            author,
        }),
        Tool::CreateFile => Call::CreateFile(CreateFileRequest {
            file: given.file()?,
            text: given.text("text")?,
            author,
        }),
        Tool::SaveFile => Call::SaveFile {
            file: given.file()?,
            author,
        },
        Tool::UnsavedFiles => Call::UnsavedFiles,
        Tool::Blocks => of_the_buffer(AskedOfTheBuffer::List),
        Tool::AddBlocks => of_the_buffer(AskedOfTheBuffer::Show(given.code_to_show()?)),
        Tool::RemoveBlocks => of_the_buffer(AskedOfTheBuffer::TakeOut(given.block_numbers()?)),
    })
}

/// The arguments of a call, to be taken one by one.
struct Given<'a> {
    tool: Tool,
    arguments: &'a Map<String, Value>,
}

impl Given<'_> {
    /// Refuses the first argument the tool does not take.
    fn refuse_any_unknown(&self) -> Result<(), ToolOutcome> {
        let unknown = self
            .arguments
            .keys()
            .find(|name| !self.tool.arguments().contains(&name.as_str()));
        match unknown {
            Some(argument) => Err(ToolOutcome::Faulty(ArgumentFault::Unknown {
                tool: self.tool,
                argument: argument.clone(),
            })),
            None => Ok(()),
        }
    }

    fn file(&self) -> Result<FilePath, ToolOutcome> {
        self.path("file")
    }

    /// The path in a required argument: for `name` `"to"` and the arguments `{"to": "src/b.rs"}`,
    /// the path `src/b.rs`. Refused are a missing argument, a path the workspace cannot take, and one to the person's notes.
    /// Every path that a tool is given is read here.
    fn path(&self, name: &'static str) -> Result<FilePath, ToolOutcome> {
        let path = FilePath::new(&self.text(name)?).map_err(refused)?;
        if path.is_the_editors_own() {
            return Err(refused(Refusal::EditorsOwn { path }));
        }
        Ok(path)
    }

    fn node(&self) -> Result<HeldNode, ToolOutcome> {
        held_node(self.text("node")?)
    }

    /// What `find` is to look for: one of `Tool::KINDS_TO_FIND`.
    fn kind_to_find(&self) -> Result<What, ToolOutcome> {
        let given = self.text("what")?;
        match given.as_str() {
            "definitions" => Ok(What::Definitions),
            "files" => Ok(What::Files),
            _ => Err(ToolOutcome::Faulty(ArgumentFault::NotAKindToFind { given })),
        }
    }

    /// The text that `search` is to look for, within one line. One with a line end in it would never be found.
    fn text_on_one_line(&self) -> Result<String, ToolOutcome> {
        let given = self.text("text")?;
        if given.contains('\n') {
            return Err(ToolOutcome::Faulty(ArgumentFault::MoreThanOneLine));
        }
        Ok(given)
    }

    /// The place of an insert: `before` or `after`, one of them. Both, or neither, is not one
    /// place.
    fn beside(&self) -> Result<Beside, ToolOutcome> {
        let before = self.optional_id("before")?;
        let after = self.optional_id("after")?;
        match (before, after) {
            (Some(id), None) => held_node(id).map(Beside::Before),
            (None, Some(id)) => held_node(id).map(Beside::After),
            (Some(_), Some(_)) | (None, None) => {
                Err(ToolOutcome::Faulty(ArgumentFault::NotOnePlace))
            }
        }
    }

    /// The id in an optional argument. `null` and `""` leave it out as an absent one does, since
    /// an agent fills in every argument of a schema: `"before": ""` beside a real `after` is an
    /// insert after that node.
    fn optional_id(&self, name: &'static str) -> Result<Option<String>, ToolOutcome> {
        let given = self.optional_text(name)?;
        Ok(given.filter(|id| !id.is_empty()))
    }

    /// The text of a required argument, taken as given: never trimmed.
    fn text(&self, name: &'static str) -> Result<String, ToolOutcome> {
        match self.arguments.get(name) {
            None => Err(ToolOutcome::Faulty(ArgumentFault::Missing {
                tool: self.tool,
                argument: name,
            })),
            Some(value) => self.as_text(name, value),
        }
    }

    /// The text of an optional argument, which `null` leaves out as an absent one does.
    fn optional_text(&self, name: &'static str) -> Result<Option<String>, ToolOutcome> {
        match self.arguments.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => self.as_text(name, value).map(Some),
        }
    }

    fn as_text(&self, name: &'static str, value: &Value) -> Result<String, ToolOutcome> {
        match value {
            Value::String(text) => Ok(text.clone()),
            _ => Err(ToolOutcome::Faulty(ArgumentFault::NotText {
                argument: name,
            })),
        }
    }

    /// `lines`, if given: the first and last line, such as `[35, 37]`.
    fn optional_lines(&self) -> Result<Option<(usize, usize)>, ToolOutcome> {
        match self.arguments.get("lines") {
            None | Some(Value::Null) => Ok(None),
            Some(value) => match two_whole_numbers(value) {
                Some(lines) => Ok(Some(lines)),
                None => Err(ToolOutcome::Faulty(ArgumentFault::NotTwoNumbers)),
            },
        }
    }

    /// What `add_blocks` is to show. Whether a path, an id or a reason is a good one is answered for each by itself.
    fn code_to_show(&self) -> Result<Vec<CodeToShow>, ToolOutcome> {
        let not_that = || ToolOutcome::Faulty(ArgumentFault::NotCodeToShow);
        let items = self.list("blocks")?.ok_or_else(not_that)?;
        items
            .iter()
            .map(|item| code_to_show(item).ok_or_else(not_that))
            .collect()
    }

    /// The numbers of the blocks that `remove_blocks` is to take out.
    fn block_numbers(&self) -> Result<Vec<BlockNumber>, ToolOutcome> {
        let not_that = || ToolOutcome::Faulty(ArgumentFault::NotBlockNumbers);
        let items = self.list("blocks")?.ok_or_else(not_that)?;
        items
            .iter()
            .map(|item| whole_number(item).map(BlockNumber).ok_or_else(not_that))
            .collect()
    }

    /// The items of a required argument, or `None` where it is no list.
    fn list(&self, name: &'static str) -> Result<Option<&Vec<Value>>, ToolOutcome> {
        match self.arguments.get(name) {
            None => Err(ToolOutcome::Faulty(ArgumentFault::Missing {
                tool: self.tool,
                argument: name,
            })),
            Some(value) => Ok(value.as_array()),
        }
    }
}

/// The node an id such as `106@5613ed51.76887934` names, or the fault that it is not an id.
fn held_node(given: String) -> Result<HeldNode, ToolOutcome> {
    let not_an_id = || {
        ToolOutcome::Faulty(ArgumentFault::NotANodeId {
            given: given.clone(),
        })
    };
    let form = ShortForm::parse(&given).ok_or_else(not_an_id)?;
    form.held().map_err(|_| not_an_id())
}

fn refused(refusal: Refusal) -> ToolOutcome {
    ToolOutcome::Refused(refusal)
}

/// `[35, 37]` as `(35, 37)`, and `[35.0, 37.0]` too, since a number with no fraction is a whole
/// number; anything else, such as `"35-37"`, `[1]`, `[1.5, 2]` or `[-1, 2]`, is `None`.
fn two_whole_numbers(value: &Value) -> Option<(usize, usize)> {
    let [first, last] = value.as_array()?.as_slice() else {
        return None;
    };
    Some((line_number(first)?, line_number(last)?))
}

/// A line number: a whole number from 0 up, written with or without a `.0`.
fn line_number(value: &Value) -> Option<usize> {
    usize::try_from(whole_number(value)?).ok()
}

/// A whole number from 0 up, written with or without a `.0`.
fn whole_number(value: &Value) -> Option<u64> {
    match value.as_u64() {
        Some(whole) => Some(whole),
        None => whole_float(value.as_f64()?),
    }
}

/// The number as a whole number from 0 up, or `None` when it has a fraction or is below 0.
fn whole_float(number: f64) -> Option<u64> {
    let in_range = number >= 0.0 && number < u64::MAX as f64;
    (in_range && number.fract() == 0.0).then_some(number as u64)
}

/// One item of `add_blocks`: an object with the texts `file` and `why`, and `node` or not, and nothing else. A `node` of
/// `null` or `""` is left out, as an agent fills in every argument of a schema.
fn code_to_show(item: &Value) -> Option<CodeToShow> {
    let given = item.as_object()?;
    let is_known = |name: &String| ["file", "node", "why"].contains(&name.as_str());
    let node = match given.get("node") {
        None | Some(Value::Null) => None,
        Some(id) => Some(id.as_str()?).filter(|id| !id.is_empty()),
    };
    given.keys().all(is_known).then_some(CodeToShow {
        file: given.get("file")?.as_str()?.to_string(),
        node: node.map(str::to_string),
        why: given.get("why")?.as_str()?.to_string(),
    })
}

// --- the workspace ---

impl Call {
    /// What the workspace or the list of the repository does with the call, as the outcome: its refusal included.
    fn made_on(self, tool_server: &ToolServer) -> ToolOutcome {
        let workspace = &*tool_server.workspace;
        let done = match self {
            Call::Find(request) => found_after_a_reading(tool_server, &request),
            Call::Nodes(request) => nodes(workspace, &request).map(|found| ToolOutcome::Nodes {
                file: request.file,
                found,
                asked: Narrowing {
                    kind: request.kind,
                    lines: request.lines,
                },
            }),
            Call::ReadNode(request) => read_node(workspace, &request).map(ToolOutcome::Read),
            Call::ReplaceNode(request) => {
                replace_node(workspace, &request).map(|replaced| ToolOutcome::Replaced {
                    node: replaced.node,
                    events: replaced.events,
                })
            }
            Call::InsertNode(request) => {
                insert_node(workspace, &request).map(|inserted| ToolOutcome::Inserted {
                    lines: inserted.lines,
                    text: inserted.text,
                    nodes: inserted.nodes,
                    events: inserted.events,
                })
            }
            Call::DeleteNode(request) => {
                delete_node(workspace, &request).map(|deleted| ToolOutcome::Deleted {
                    lines: deleted.lines,
                    text: deleted.text,
                    events: deleted.events,
                })
            }
            Call::DeleteFile(request) => {
                delete_file(workspace, &request).map(|events| ToolOutcome::FileDeleted {
                    file: request.file,
                    events,
                })
            }
            Call::RenameFile(request) => {
                rename_file(workspace, &request).map(|events| ToolOutcome::Renamed {
                    file: request.file,
                    to: request.to,
                    events,
                })
            }
            Call::CreateFile(request) => {
                create_file(workspace, &request).map(|created| ToolOutcome::Created {
                    file: request.file,
                    node: Box::new(created.file),
                    events: created.events,
                })
            }
            Call::SaveFile { file, author } => {
                let request = SaveFileRequest {
                    file: Some(file.clone()),
                    author,
                };
                save_file(workspace, &request).map(|events| ToolOutcome::Saved { file, events })
            }
            Call::UnsavedFiles => unsaved_files(workspace)
                .map(|unsaved| ToolOutcome::Unsaved(without_the_editors_own(unsaved))),
            Call::Buffer(request) => {
                Ok(ToolOutcome::Buffer(call_buffer_tool(tool_server, &request)))
            }
        };
        done.unwrap_or_else(refused)
    }
}

/// An agent looks for what was written a moment ago, by itself or by another program such as `cargo fmt`. So the files
/// that the core holds are looked at on the disk first, and then the repository is read once more, before the search.
fn found_after_a_reading(
    tool_server: &ToolServer,
    request: &FindRequest,
) -> Result<ToolOutcome, Refusal> {
    wait_for_a_new_look(&tool_server.workspace);
    wait_for_a_new_reading(&tool_server.definitions);
    let what = request.what;
    let mut found = find(&tool_server.definitions, request)?;
    found.rows.retain(|row| !row.file.is_the_editors_own());
    Ok(ToolOutcome::Found { what, found })
}

/// The person's notes are named to no agent.
fn without_the_editors_own(mut unsaved: Vec<UnsavedFile>) -> Vec<UnsavedFile> {
    unsaved.retain(|one| !one.file.is_the_editors_own());
    unsaved
}
