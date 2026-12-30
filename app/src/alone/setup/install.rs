//! Putting doodle-with-me into Claude Code, and taking it out again.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::infra::speech;

use super::claude::{Server, on_path};
use super::files::{self, Record, Restore};
use super::local;
use super::settings::{self, Ours};
use super::{Machine, Talk, Way, calls, claude};

const SKILL: &str = include_str!("../../../../skill/SKILL.md");
/// Where Homebrew and the system put espeak-ng, as speech looks for it.
const ESPEAK: [&str; 3] = [
    "/opt/homebrew/bin/espeak-ng",
    "/usr/local/bin/espeak-ng",
    "/usr/bin/espeak-ng",
];

/// Whether the voice chosen may need espeak-ng: only Kokoro uses it, and it is the spare of the
/// default voice too.
pub(super) fn needs_espeak(voice: Option<&str>) -> bool {
    voice != Some("chatterbox")
}

pub(super) fn espeak() -> bool {
    ESPEAK.iter().any(|place| Path::new(place).is_file()) || on_path("espeak-ng")
}

fn text(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| format!("{} is not a name Claude Code can hold", path.display()))
}

fn cannot(what: &Path) -> impl FnOnce(std::io::Error) -> String {
    move |error| format!("cannot use {}: {error}", what.display())
}

pub(super) fn ours(machine: &Machine, record: Option<&Record>) -> Ours {
    Ours {
        bin: machine.bin(),
        recorded: record.map(|record| record.program.clone()),
    }
}

/// Whether this server is one we added: our program, or the address with our secret.
pub(super) fn our_server(machine: &Machine, server: &Server, record: Option<&Record>) -> bool {
    if server.url.is_empty() {
        return ours(machine, record).is(&server.command);
    }
    let Some(port) = record.and_then(|record| record.http) else {
        return false;
    };
    local::token(&machine.token()).is_ok_and(|token| *server == local::server(port, &token))
}

/// The local server, when Claude Code is to be given an address.
struct Local {
    port: u16,
    token: String,
    /// What macOS is told, and what it was told before.
    description: String,
    before: Option<String>,
}

/// The server Claude Code should start.
fn server(machine: &Machine, voice: Option<&str>) -> Result<Server, String> {
    let mut args = vec!["--models".to_owned(), text(&machine.models())?.to_owned()];
    if let Some(voice) = voice {
        args.extend(["--voice".to_owned(), voice.to_owned()]);
    }
    Ok(Server {
        command: text(&machine.program)?.to_owned(),
        args,
        ..Server::default()
    })
}

struct Plan {
    /// The voice the person chose.
    voice: Option<String>,
    settings: PathBuf,
    /// As the file stands. `None` when there is none.
    before: Option<String>,
    added: settings::Added,
    server: Server,
    local: Option<Local>,
    /// The person asked for this way, now or before.
    stdio: bool,
    /// A server started at login is to be stopped and taken away.
    leaving: bool,
    program: String,
    /// The server Claude Code has under our name now.
    has: Option<Server>,
    skill: Option<String>,
}

impl Plan {
    fn settings_change(&self) -> bool {
        self.before.as_deref() != Some(self.added.text.as_str())
    }

    fn server_changes(&self) -> bool {
        self.has.as_ref() != Some(&self.server)
    }

    fn skill_changes(&self) -> bool {
        self.skill.as_deref() != Some(SKILL)
    }

    fn local_changes(&self) -> bool {
        self.local
            .as_ref()
            .is_some_and(|local| local.before.as_ref() != Some(&local.description))
    }

    fn changes(&self) -> bool {
        self.leaving
            || self.local_changes()
            || self.settings_change()
            || self.server_changes()
            || self.skill_changes()
    }
}

/// The voice asked for now, or the one asked for before.
fn chosen(record: Option<&Record>, asked: Option<&str>) -> Option<String> {
    match asked {
        Some("auto") => None,
        Some(voice) => Some(voice.to_owned()),
        None => record.and_then(|record| record.voice.clone()),
    }
}

fn plan(
    machine: &Machine,
    record: Option<&Record>,
    way: Option<Way>,
    asked: Option<&str>,
) -> Result<Plan, String> {
    let voice = chosen(record, asked);
    let settings = machine.claude.settings();
    let before = files::read(&settings).map_err(cannot(&settings))?;
    let ours = ours(machine, record);
    let program = text(&machine.program)?.to_owned();
    let used = record.and_then(|record| record.http);
    // Once chosen it stays: an update doesn't have to be told again.
    let stdio = way.map_or_else(
        || record.is_some_and(|record| record.stdio),
        |way| way == Way::Stdio,
    );
    let leaving = stdio && (machine.login.file().exists() || machine.token().exists());
    let local = (!stdio)
        .then(|| {
            let port = local::port(used, machine.login.port)?;
            let file = machine.login.file();
            Ok::<_, String>(Local {
                port,
                token: local::token(&machine.token())?,
                description: local::description(
                    &program,
                    port,
                    &machine.token(),
                    &machine.models(),
                    voice.as_deref(),
                )?,
                before: files::read(&file).map_err(cannot(&file))?,
            })
        })
        .transpose()?;
    let server = match &local {
        Some(local) => local::server(local.port, &local.token),
        None => server(machine, voice.as_deref())?,
    };
    let added =
        settings::add(before.as_deref().unwrap_or("{}\n"), &program, &ours).map_err(|why| {
            format!(
                "{}: {why}. Fix it, or move it aside, and run setup again.",
                settings.display()
            )
        })?;
    let has = machine.claude.server()?;
    if has
        .as_ref()
        .is_some_and(|has| !our_server(machine, has, record) && *has != server)
    {
        return Err(format!(
            "Claude Code already has a server called {} that isn't ours, so nothing was changed. \
             Take it out with `claude mcp remove --scope user {}` and run setup again.",
            claude::SERVER,
            claude::SERVER
        ));
    }
    let skill = machine.claude.skill();
    let skill = files::read(&skill).map_err(cannot(&skill))?;
    Ok(Plan {
        voice,
        settings,
        before,
        added,
        server,
        local,
        stdio,
        leaving,
        program,
        has,
        skill,
    })
}

fn show(machine: &Machine, record: Option<&Record>, plan: &Plan, talk: &mut Talk<'_>) {
    let program = &plan.program;
    talk.say("Setup will:");
    if let Some(local) = &plan.local {
        talk.say(&format!(
            "\n1. Start a small server when you log in. It listens on this computer only, on port {}\n   (this adds {}).\n   macOS may show a \"background item added\" notice. That's this.\n   Give Claude Code its address and a secret, for all your projects\n   (claude mcp add --scope user, which writes {}):\n   {}",
            local.port,
            machine.login.file().display(),
            machine.claude.state.display(),
            plan.server.url
        ));
        if record.is_some_and(|record| record.http.is_none()) {
            talk.say(&format!(
                "\n   This is a change. Until now Claude Code started the program itself; from now on it\n   uses this server. To keep it the old way, say no and run:\n   {STDIO}"
            ));
        }
    } else {
        talk.say(&format!(
        "\n1. Add the whiteboard's tools to Claude Code, for all your projects\n   (claude mcp add --scope user, which writes {}):\n   {program} {}",
        machine.claude.state.display(),
        plan.server.args.join(" ")
        ));
        if plan.leaving {
            talk.say(&format!(
                "   It also stops the server that starts when you log in, and deletes\n   {} and its secret.",
                machine.login.file().display()
            ));
        }
    }
    talk.say(&format!(
        "\n2. Add to {}:\n   - a hook before each tool call, so you can cut in, and when a session is\n     compacted or resumed: {program} hook\n   - permission for the call's own tools (\"{}\"), so they don't stop to ask",
        plan.settings.display(),
        settings::PERMISSION
    ));
    talk.say(&format!(
        "\n3. Add the skill that teaches your agent some phone manners:\n   {}",
        machine.claude.skill().display()
    ));
    talk.say(&format!(
        "\n   A dated copy of each settings file is kept in {}",
        machine.backups().display()
    ));
}

/// What to run to have Claude Code start the program itself.
const STDIO: &str = "npx doodle-with-me@beta --stdio";

/// What was there before the server changed, so that it can be put back.
struct Kept {
    record: Option<String>,
    token: Option<String>,
    login: Option<String>,
}

impl Kept {
    fn of(machine: &Machine) -> Result<Self, String> {
        let read = |path: &Path| files::read(path).map_err(cannot(path));
        Ok(Self {
            record: read(&machine.record())?,
            token: read(&machine.token())?,
            login: read(&machine.login.file())?,
        })
    }

    /// Best effort: what can't be put back is left for `remove`.
    fn put_back(&self, machine: &Machine, port: Option<u16>) {
        let put = |path: &Path, text: Option<&String>| {
            text.map_or_else(
                || std::fs::remove_file(path),
                |text| files::write(path, text),
            )
            .ok();
        };
        machine.login.stop();
        put(&machine.token(), self.token.as_ref());
        put(&machine.login.file(), self.login.as_ref());
        if self.login.is_some()
            && let Some(port) = port
        {
            machine.login.start(port).ok();
        }
        put(&machine.record(), self.record.as_ref());
    }
}

/// Starts the server if there is to be one, and points Claude Code at what it should use.
fn connect(machine: &Machine, plan: &Plan) -> Result<(), String> {
    if let Some(local) = &plan.local {
        let (token, file) = (machine.token(), machine.login.file());
        files::write(&token, &local.token).map_err(cannot(&token))?;
        files::write(&file, &local.description).map_err(cannot(&file))?;
        machine.login.start(local.port)?;
    }
    if plan.server_changes() {
        files::backup(&machine.claude.state, &machine.backups())
            .map_err(cannot(&machine.claude.state))?;
        if plan.has.is_some() {
            machine.claude.remove_server()?;
        }
        if let Err(why) = machine.claude.add_server(&plan.server) {
            if let Some(has) = &plan.has {
                machine.claude.add_server(has).ok();
            }
            return Err(why);
        }
    }
    Ok(())
}

/// Stops the server that starts at login, and takes away what it needed.
fn unserve(machine: &Machine) -> Result<(), String> {
    let login = machine.login.file();
    if login.exists() {
        machine.login.stop();
        std::fs::remove_file(&login).map_err(cannot(&login))?;
    }
    // It may never have been made.
    std::fs::remove_file(machine.token()).ok();
    Ok(())
}

/// Writes what the plan says into Claude Code.
fn apply(machine: &Machine, record: Option<&Record>, plan: &Plan) -> Result<(), String> {
    let support = &machine.support;
    files::private_dir(support).map_err(cannot(support))?;
    // What can be undone byte for byte: our change and nobody else's since.
    let restore = match record.map(|record| &record.restore) {
        Some(Some(last)) if Some(&last.after) == plan.before.as_ref() => Some(Restore {
            before: last.before.clone(),
            after: plan.added.text.clone(),
        }),
        None if !plan
            .before
            .as_deref()
            .is_some_and(|text| settings::installed(text, &plan.program)) =>
        {
            Some(Restore {
                before: plan.before.clone(),
                after: plan.added.text.clone(),
            })
        }
        _ => None,
    };
    let next = Record {
        program: plan.program.clone(),
        permission: plan.added.permission || record.is_some_and(|r| r.permission),
        restore,
        http: plan.local.as_ref().map(|local| local.port),
        stdio: plan.stdio,
        skill: Some(SKILL.to_owned()),
        voice: plan.voice.clone(),
    };
    let kept = Kept::of(machine)?;
    // First, so that whatever happens next can be undone.
    files::save(&machine.record(), &next).map_err(cannot(&machine.record()))?;
    if let Err(why) = connect(machine, plan) {
        kept.put_back(machine, record.and_then(|record| record.http));
        return Err(if plan.local.is_some() {
            format!(
                "{why}\nNothing was changed. To set it up without a server that starts at login, \
                 run:\n  {STDIO}"
            )
        } else {
            why
        });
    }
    if plan.leaving {
        unserve(machine)?;
    }
    if plan.settings_change() {
        files::backup(&plan.settings, &machine.backups()).map_err(cannot(&plan.settings))?;
        files::write(&plan.settings, &plan.added.text).map_err(cannot(&plan.settings))?;
    }
    if plan.skill_changes() {
        let skill = machine.claude.skill();
        if plan.skill.is_some() {
            files::backup(&skill, &machine.backups()).map_err(cannot(&skill))?;
        }
        files::write(&skill, SKILL).map_err(cannot(&skill))?;
    }
    Ok(())
}

/// Older versions of the program, which nothing points at any more.
fn sweep(machine: &Machine) {
    let Ok(current) = machine.program.strip_prefix(machine.bin()) else {
        return;
    };
    let Some(keep) = current.components().next() else {
        return;
    };
    let Ok(versions) = std::fs::read_dir(machine.bin()) else {
        return;
    };
    for version in versions.flatten() {
        if version.file_name() != keep.as_os_str() {
            std::fs::remove_dir_all(version.path()).ok();
        }
    }
}

fn models(
    machine: &Machine,
    talk: &mut Talk<'_>,
    job: &str,
    voice: Option<&str>,
) -> Result<bool, String> {
    talk.out.flush().ok();
    let mut args = vec![OsStr::new(job)];
    if let Some(voice) = voice {
        args.extend([OsStr::new("--voice"), OsStr::new(voice)]);
    }
    speech::tend(&machine.speech(), &machine.models(), &args)
        .map_err(|error| format!("cannot run {}: {error}", machine.speech().display()))
}

fn voice(talk: &mut Talk<'_>, asked: Option<&str>) {
    if !needs_espeak(asked) || espeak() {
        return;
    }
    talk.say(
        "\nOne thing is missing. espeak-ng turns words into sounds for the voice. Its licence (GPL) \
         means we can't ship it.",
    );
    let brew = on_path("brew");
    if brew && talk.yes("Run `brew install espeak-ng` now?") {
        talk.out.flush().ok();
        let done = Command::new("brew").args(["install", "espeak-ng"]).status();
        if done.is_ok_and(|status| status.success()) {
            return;
        }
        talk.say("That didn't work.");
    }
    talk.say(if brew {
        "Get it with: brew install espeak-ng"
    } else {
        "Get Homebrew from https://brew.sh, then: brew install espeak-ng"
    });
}

pub(super) fn setup(
    machine: &Machine,
    talk: &mut Talk<'_>,
    way: Option<Way>,
    asked: Option<&str>,
) -> Result<bool, String> {
    let version = machine.claude.version().map_err(|why| {
        format!("Claude Code is needed and wasn't found ({why}). Install it, then run setup again.")
    })?;
    if !machine.speech().is_file() {
        return Err(format!("{} is missing", machine.speech().display()));
    }
    let record = files::load(&machine.record()).map_err(cannot(&machine.record()))?;
    let plan = plan(machine, record.as_ref(), way, asked)?;
    talk.say(&format!(
        "doodle-with-me {}, Claude Code {version}\n",
        env!("CARGO_PKG_VERSION")
    ));
    if plan.changes() {
        show(machine, record.as_ref(), &plan, talk);
        talk.say(&format!(
            "\n4. Download the speech models into {}:",
            machine.models().display()
        ));
        if !models(machine, talk, "--list", plan.voice.as_deref())? {
            return Err("the models could not be listed".to_owned());
        }
        if !talk.yes("\nDo all of this?") {
            talk.say("Nothing was changed.");
            return Ok(false);
        }
        apply(machine, record.as_ref(), &plan)?;
        sweep(machine);
        talk.say("Claude Code is set up.");
    } else {
        // Asking for the way it already is must still be remembered.
        if let Some(mut record) = record.filter(|record| record.stdio != plan.stdio) {
            record.stdio = plan.stdio;
            files::save(&machine.record(), &record).map_err(cannot(&machine.record()))?;
        }
        talk.say("Claude Code is already set up.");
    }
    if !models(machine, talk, "--fetch", plan.voice.as_deref())? {
        talk.say("The models aren't all here yet. Run setup again and it carries on.");
        return Ok(false);
    }
    voice(talk, plan.voice.as_deref());
    talk.say("\nReady. In Claude Code, say \"doodle with me\". Sessions that are already open need a restart.");
    Ok(true)
}

/// Takes our entries out of the settings. Says whether the file is as it was before setup.
fn leave_settings(
    machine: &Machine,
    record: Option<&Record>,
    talk: &mut Talk<'_>,
) -> Result<bool, String> {
    let path = machine.claude.settings();
    let Some(now) = files::read(&path).map_err(cannot(&path))? else {
        return Ok(true);
    };
    if let Some(Restore { before, after }) = record.and_then(|record| record.restore.as_ref())
        && *after == now
    {
        before
            .as_ref()
            .map_or_else(
                || std::fs::remove_file(&path),
                |before| files::write(&path, before),
            )
            .map_err(cannot(&path))?;
        talk.say(&format!("{} is as it was before setup.", path.display()));
        return Ok(true);
    }
    let permission = record.is_some_and(|record| record.permission);
    match settings::strip(&now, &ours(machine, record), permission) {
        Ok(without) if without == now => Ok(true),
        Ok(without) => {
            files::backup(&path, &machine.backups()).map_err(cannot(&path))?;
            files::write(&path, &without).map_err(cannot(&path))?;
            talk.say(&format!(
                "{} changed after setup, so it isn't put back byte for byte: only our entries came out, and the rest stays.",
                path.display()
            ));
            Ok(false)
        }
        Err(why) => {
            talk.say(&format!(
                "{}: {why}. Take out by hand: the hooks that run doodle-with-me, and \"{}\" under permissions.",
                path.display(),
                settings::PERMISSION
            ));
            Ok(false)
        }
    }
}

fn leave_skill(
    machine: &Machine,
    record: Option<&Record>,
    talk: &mut Talk<'_>,
) -> Result<(), String> {
    let path = machine.claude.skill();
    let Some(now) = files::read(&path).map_err(cannot(&path))? else {
        return Ok(());
    };
    if now != SKILL && record.and_then(|r| r.skill.as_deref()) != Some(now.as_str()) {
        talk.say(&format!("{} was changed, so it stays.", path.display()));
        return Ok(());
    }
    std::fs::remove_file(&path).map_err(cannot(&path))?;
    // Only the folders that are empty now.
    for folder in path.ancestors().skip(1).take(2) {
        std::fs::remove_dir(folder).ok();
    }
    Ok(())
}

pub(super) fn remove(machine: &Machine, talk: &mut Talk<'_>) -> Result<bool, String> {
    let record = files::load(&machine.record()).map_err(cannot(&machine.record()))?;
    if !talk.yes("Take doodle-with-me out of Claude Code?") {
        talk.say("Nothing was changed.");
        return Ok(false);
    }
    let exact = leave_settings(machine, record.as_ref(), talk)?;
    let mut clean = true;
    match machine.claude.server()? {
        Some(server) if our_server(machine, &server, record.as_ref()) => {
            files::backup(&machine.claude.state, &machine.backups())
                .map_err(cannot(&machine.claude.state))?;
            if let Err(why) = machine.claude.remove_server() {
                talk.say(&format!(
                    "{why}\nTake the server out with: claude mcp remove --scope user {}",
                    claude::SERVER
                ));
                clean = false;
            }
        }
        _ => {}
    }
    unserve(machine)?;
    leave_skill(machine, record.as_ref(), talk)?;

    let kept = machine.models();
    if kept.exists() || kept.is_symlink() {
        if talk.yes(&format!("Delete the speech models in {}?", kept.display())) {
            if !models(machine, talk, "--remove", None)? {
                clean = false;
            }
        } else {
            talk.say("The models stay.");
        }
    }
    let saved = calls::saved(&machine.project);
    if !saved.is_empty()
        && talk.yes(&format!(
            "Delete the {} saved call(s) in this folder, {}?",
            saved.len(),
            machine.project.display()
        ))
    {
        for call in saved {
            std::fs::remove_dir_all(&call.path).map_err(cannot(&call.path))?;
        }
        calls::tidy(&machine.project);
    }
    talk.say("Calls saved in other projects stay in their .doodle-with-me folders.");

    if exact && clean {
        std::fs::remove_dir_all(machine.backups()).ok();
    } else {
        talk.say(&format!(
            "Copies of your settings from before are in {}",
            machine.backups().display()
        ));
    }
    std::fs::remove_file(machine.record()).ok();
    // Last: the speech program in it was needed above.
    std::fs::remove_dir_all(machine.bin()).ok();
    // Gone if nothing is left in it.
    std::fs::remove_dir(&machine.support).ok();
    talk.say("Removed.");
    Ok(clean)
}
