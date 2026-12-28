//! What we put into Claude Code's `settings.json` and take out again: the hook, on two events, and
//! the permission for our own tools. Only our own entries are ever touched.

use std::path::{Path, PathBuf};

use super::json::{self, Node};

/// Lets the agent use our tools without asking each time: a call can't wait for that.
pub(super) const PERMISSION: &str = "mcp__doodle-with-me";

/// The events the hook is on, and which of their calls.
const EVENTS: [(&str, &str); 2] = [
    ("PreToolUse", "*"),
    // These say when Claude's memory of the call was cut, so it is sent the board again.
    ("SessionStart", "compact|clear|resume|fork"),
];

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum SettingsError {
    #[error("it is not whole JSON, so it is left as it is")]
    NotJson,
    #[error("its \"{0}\" is not what Claude Code expects there, so it is left as it is")]
    Odd(&'static str),
}

/// Which programs are ours: any version under our own folder, and the one a record names.
#[derive(Debug, Clone)]
pub(super) struct Ours {
    pub(super) bin: PathBuf,
    pub(super) recorded: Option<String>,
}

impl Ours {
    pub(super) fn is(&self, command: &str) -> bool {
        let path = Path::new(command);
        self.recorded.as_deref() == Some(command)
            || (path.starts_with(&self.bin)
                && path.file_name().is_some_and(|n| n == "doodle-with-me"))
    }
}

fn quoted(text: &str) -> String {
    serde_json::Value::String(text.to_owned()).to_string()
}

fn group(matcher: &str, program: &str) -> String {
    format!(
        "{{\n  \"matcher\": {},\n  \"hooks\": [\n    {{\n      \"type\": \"command\",\n      \
         \"command\": {},\n      \"args\": [\"hook\"],\n      \"timeout\": 2\n    }}\n  ]\n}}",
        quoted(matcher),
        quoted(program)
    )
}

fn root(text: &str) -> Result<Node, SettingsError> {
    let root = json::parse(text).ok_or(SettingsError::NotJson)?;
    if matches!(root.kind, json::Kind::Object(_)) {
        Ok(root)
    } else {
        Err(SettingsError::Odd("outermost value"))
    }
}

fn find<'a>(node: &'a Node, path: &[&str]) -> Option<&'a Node> {
    path.iter().try_fold(node, |node, name| node.get(name))
}

/// The text with something at `path`, which is made empty if it was not there.
fn ensure(text: &str, path: [&'static str; 2], empty: &str) -> Result<String, SettingsError> {
    let [outer, inner] = path;
    let mut text = text.to_owned();
    if root(&text)?.get(outer).is_none() {
        let into = root(&text)?;
        text = json::append(&text, &into, &format!("{}: {{}}", quoted(outer)))
            .ok_or(SettingsError::Odd(outer))?;
    }
    let tree = root(&text)?;
    let into = tree.get(outer).ok_or(SettingsError::Odd(outer))?;
    if !matches!(into.kind, json::Kind::Object(_)) {
        return Err(SettingsError::Odd(outer));
    }
    if into.get(inner).is_none() {
        text = json::append(&text, into, &format!("{}: {empty}", quoted(inner)))
            .ok_or(SettingsError::Odd(inner))?;
    }
    Ok(text)
}

fn push(text: &str, path: [&'static str; 2], item: &str) -> Result<String, SettingsError> {
    let text = ensure(text, path, "[]")?;
    let tree = root(&text)?;
    let into = find(&tree, &path)
        .filter(|node| matches!(node.kind, json::Kind::Array(_)))
        .ok_or(SettingsError::Odd(path[1]))?;
    json::append(&text, into, item).ok_or(SettingsError::Odd(path[1]))
}

fn string(text: &str, node: &Node) -> Option<String> {
    serde_json::from_str(node.of(text)).ok()
}

fn is_hook(text: &str, hook: &Node, ours: &Ours) -> bool {
    hook.get("command")
        .and_then(|command| string(text, command))
        .is_some_and(|command| ours.is(&command))
}

/// Where the first hook of ours is: event, group and place in the group.
fn first_hook(text: &str, tree: &Node, ours: &Ours) -> Option<(usize, usize, usize)> {
    tree.get("hooks")?
        .members()
        .iter()
        .enumerate()
        .find_map(|(event, member)| {
            member
                .value
                .items()
                .iter()
                .enumerate()
                .find_map(|(group, entry)| {
                    let hooks = entry.get("hooks")?.items();
                    let at = hooks.iter().position(|hook| is_hook(text, hook, ours))?;
                    Some((event, group, at))
                })
        })
}

/// The member of the outermost object named `name`, and its place there.
fn place_of(node: &Node, name: &str) -> Option<usize> {
    node.members().iter().rposition(|member| member.key == name)
}

/// Takes one hook of ours out, and whatever held nothing else.
fn take_hook(text: &str, ours: &Ours) -> Result<Option<String>, SettingsError> {
    let odd = SettingsError::Odd("hooks");
    let tree = root(text)?;
    let Some((event, group, at)) = first_hook(text, &tree, ours) else {
        return Ok(None);
    };
    let without = || -> Option<String> {
        let all = tree.get("hooks")?;
        let groups = &all.members().get(event)?.value;
        let hooks = groups.items().get(group)?.get("hooks")?;
        if hooks.items().len() > 1 {
            json::remove(text, hooks, at)
        } else if groups.items().len() > 1 {
            json::remove(text, groups, group)
        } else if all.members().len() > 1 {
            json::remove(text, all, event)
        } else {
            json::remove(text, &tree, place_of(&tree, "hooks")?)
        }
    };
    without().map(Some).ok_or(odd)
}

fn take_permission(text: &str) -> Result<String, SettingsError> {
    let odd = SettingsError::Odd("permissions");
    let tree = root(text)?;
    let Some(allow) = find(&tree, &["permissions", "allow"]) else {
        return Ok(text.to_owned());
    };
    let Some(at) = allow
        .items()
        .iter()
        .position(|item| string(text, item).as_deref() == Some(PERMISSION))
    else {
        return Ok(text.to_owned());
    };
    let without = || -> Option<String> {
        let permissions = tree.get("permissions")?;
        if allow.items().len() > 1 {
            json::remove(text, allow, at)
        } else if permissions.members().len() > 1 {
            json::remove(text, permissions, place_of(permissions, "allow")?)
        } else {
            json::remove(text, &tree, place_of(&tree, "permissions")?)
        }
    };
    without().ok_or(odd)
}

/// The settings without our hooks, and without the permission if we are the ones who gave it.
pub(super) fn strip(text: &str, ours: &Ours, permission: bool) -> Result<String, SettingsError> {
    let mut text = text.to_owned();
    while let Some(without) = take_hook(&text, ours)? {
        text = without;
    }
    if permission {
        text = take_permission(&text)?;
    }
    Ok(text)
}

fn allowed(text: &str, tree: &Node) -> bool {
    find(tree, &["permissions", "allow"]).is_some_and(|allow| {
        allow
            .items()
            .iter()
            .any(|item| string(text, item).as_deref() == Some(PERMISSION))
    })
}

/// Whether the hook is there for this program on both events, and the permission too.
pub(super) fn installed(text: &str, program: &str) -> bool {
    let Ok(tree) = root(text) else { return false };
    let on = |event: &str| {
        find(&tree, &["hooks", event]).is_some_and(|groups| {
            groups.items().iter().any(|entry| {
                entry.get("hooks").is_some_and(|hooks| {
                    hooks.items().iter().any(|hook| {
                        hook.get("command").and_then(|c| string(text, c)).as_deref()
                            == Some(program)
                    })
                })
            })
        })
    };
    EVENTS.iter().all(|(event, _)| on(event)) && allowed(text, &tree)
}

/// Whether an older hook of ours is there too.
fn stale(text: &str, tree: &Node, program: &str, ours: &Ours) -> bool {
    tree.get("hooks").is_some_and(|hooks| {
        hooks
            .members()
            .iter()
            .flat_map(|event| event.value.items())
            .filter_map(|group| group.get("hooks"))
            .flat_map(Node::items)
            .filter_map(|hook| hook.get("command").and_then(|c| string(text, c)))
            .any(|command| command != program && ours.is(&command))
    })
}

/// Whether hooks are switched off altogether.
pub(super) fn hooks_off(text: &str) -> bool {
    root(text).is_ok_and(|tree| {
        tree.get("disableAllHooks")
            .is_some_and(|off| off.of(text) == "true")
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Added {
    pub(super) text: String,
    /// The permission was not there before, so it is ours to take back.
    pub(super) permission: bool,
}

/// The settings with our entries for this program, in place of any older ones of ours.
pub(super) fn add(text: &str, program: &str, ours: &Ours) -> Result<Added, SettingsError> {
    let tree = root(text)?;
    let had = allowed(text, &tree);
    if installed(text, program) && !stale(text, &tree, program, ours) {
        return Ok(Added {
            text: text.to_owned(),
            permission: false,
        });
    }
    let mut text = strip(text, ours, false)?;
    for (event, matcher) in EVENTS {
        text = push(&text, ["hooks", event], &group(matcher, program))?;
    }
    if !had {
        text = push(&text, ["permissions", "allow"], &quoted(PERMISSION))?;
    }
    Ok(Added {
        text,
        permission: !had,
    })
}

#[cfg(test)]
mod tests;
