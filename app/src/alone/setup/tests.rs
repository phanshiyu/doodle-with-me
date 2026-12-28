//! Setup and remove in a home of their own, with stand-ins for Claude Code and the speech program.

use std::fs;
use std::io::Cursor;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::claude::Claude;
use super::local::Login;
use super::{Machine, Talk, calls, check, install};

/// A home folder that goes away with the test.
struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn script(path: &Path, text: &str) {
    assert!(
        path.parent()
            .is_some_and(|dir| fs::create_dir_all(dir).is_ok())
    );
    assert!(fs::write(path, text).is_ok());
    assert!(fs::set_permissions(path, fs::Permissions::from_mode(0o755)).is_ok());
}

/// Keeps the servers the way Claude Code does, in `.claude.json`.
const CLAUDE: &str = r#"#!/usr/bin/env python3
import json, os, sys
state = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".claude.json")
args = sys.argv[1:]
if args == ["--version"]:
    print("9.9.9 (stand-in)")
    sys.exit()
data = json.load(open(state)) if os.path.exists(state) else {}
servers = data.setdefault("mcpServers", {})
if args[:4] == ["mcp", "add", "--scope", "user"]:
    name, command = args[4], args[6]
    if name in servers:
        sys.exit("MCP server already exists")
    servers[name] = {"type": "stdio", "command": command, "args": args[7:], "env": {}}
    if args[4:6] == ["--transport", "http"]:
        del servers[name]
        key, value = args[9].split(": ", 1)
        servers[args[6]] = {"type": "http", "url": args[7], "headers": {key: value}}
elif args[:4] == ["mcp", "remove", "--scope", "user"]:
    del servers[args[4]]
else:
    sys.exit("odd arguments")
json.dump(data, open(state, "w"), indent=2)
"#;

/// Starts and stops what a description says, as far as the port: something has to answer there.
const LAUNCHCTL: &str = r#"#!/usr/bin/env python3
import os, plistlib, signal, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__))
running = os.path.join(here, "running")
if sys.argv[1] == "bootstrap":
    if os.path.exists(running):
        sys.exit(5)
    arguments = plistlib.load(open(sys.argv[3], "rb"))["ProgramArguments"]
    port = arguments[arguments.index("--port") + 1]
    code = "import socket,sys,time\\ns=socket.create_server(('127.0.0.1',int(sys.argv[1])))\\ntime.sleep(60)"
    code = code.replace("\\\\n", "\\n")
    child = subprocess.Popen([sys.executable, "-c", code, port], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    open(running, "w").write(str(child.pid))
elif sys.argv[1] == "bootout":
    if not os.path.exists(running):
        sys.exit(3)
    os.kill(int(open(running).read()), signal.SIGKILL)
    os.remove(running)
"#;

/// Fetching makes a models folder, removing takes it away.
const SPEECH: &str = r#"#!/bin/sh
job=$1
for last; do :; done
case $job in
  --fetch) mkdir -p "$last" && echo pretend > "$last/model" ;;
  --remove) rm -rf "$last" ;;
  --list) echo "one model, under a licence" ;;
esac
"#;

impl Home {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dwm setup {name} {}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        assert!(fs::create_dir_all(dir.join("project")).is_ok());
        script(&dir.join("stand-in/claude"), CLAUDE);
        script(&dir.join("stand-in/launchctl"), LAUNCHCTL);
        Self(dir)
    }

    fn support(&self) -> PathBuf {
        self.0.join("Library/Application Support/doodle-with-me")
    }

    fn machine(&self, version: &str) -> Machine {
        let bin = self.support().join("bin").join(version);
        script(&bin.join("doodle-with-me"), "#!/bin/sh\n");
        script(&bin.join("doodle-speech"), SPEECH);
        let mut claude = Claude::at(&self.0, None);
        claude.program = self.0.join("stand-in/claude").into_os_string();
        Machine {
            support: self.support(),
            claude,
            login: Login {
                folder: self.0.join("Library/LaunchAgents"),
                launchctl: self.0.join("stand-in/launchctl"),
            },
            program: bin.join("doodle-with-me"),
            project: self.0.join("project"),
        }
    }

    fn settings(&self) -> PathBuf {
        self.0.join(".claude/settings.json")
    }

    fn write_settings(&self, text: &str) {
        assert!(fs::create_dir_all(self.0.join(".claude")).is_ok());
        assert!(fs::write(self.settings(), text).is_ok());
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_default()
    }
}

/// Runs something with these answers typed, and returns what was shown.
fn typed<T>(answers: &str, run: impl FnOnce(&mut Talk<'_>) -> T) -> (T, String) {
    let mut input = Cursor::new(answers.as_bytes().to_vec());
    let mut out = Vec::new();
    let done = run(&mut Talk {
        input: &mut input,
        out: &mut out,
    });
    (done, String::from_utf8_lossy(&out).into_owned())
}

fn set_up(machine: &Machine, answers: &str) -> (Result<bool, String>, String) {
    typed(answers, |talk| install::setup(machine, talk, false))
}

fn take_out(machine: &Machine, answers: &str) -> (Result<bool, String>, String) {
    typed(answers, |talk| install::remove(machine, talk))
}

const MINE: &str = "{\n  \"model\": \"opus\",\n  \"hooks\": {\n    \"Stop\": [\n      {\"hooks\": [{\"type\": \"command\", \"command\": \"say done\"}]}\n    ]\n  }\n}\n";

#[test]
fn setup_then_remove_leaves_the_settings_byte_for_byte() {
    let home = Home::new("round");
    home.write_settings(MINE);
    let other = "{\n  \"mcpServers\": {\n    \"other\": {\n      \"command\": \"x\"\n    }\n  }\n}";
    assert!(fs::write(home.0.join(".claude.json"), other).is_ok());
    let machine = home.machine("0.1.0");

    let (done, shown) = set_up(&machine, "y\n");
    assert_eq!(done, Ok(true), "{shown}");
    // Everything it adds was shown before it asked.
    for part in [
        "claude mcp add --scope user",
        "hook before each tool call",
        "mcp__doodle-with-me",
        "SKILL.md",
        // The models' names and licences follow, printed by the speech program itself.
        "Download the speech models",
    ] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
    let settings = home.read(".claude/settings.json");
    assert!(
        settings.contains("say done") && settings.contains("\"hook\""),
        "{settings}"
    );
    assert!(home.read(".claude.json").contains("--models"));
    assert!(
        home.read(".claude/skills/doodle-with-me/SKILL.md")
            .contains("doodle with me")
    );
    assert!(machine.models().join("model").exists());
    let copies = fs::read_dir(machine.backups()).map(Iterator::count);
    assert!(
        copies.is_ok_and(|count| count == 2),
        "one of each file that changed"
    );

    // Again: nothing to ask, nothing changes.
    let (done, shown) = set_up(&machine, "");
    assert_eq!(done, Ok(true), "{shown}");
    assert!(shown.contains("already set up"), "{shown}");
    assert_eq!(home.read(".claude/settings.json"), settings);

    let (done, shown) = take_out(&machine, "y\ny\n");
    assert_eq!(done, Ok(true), "{shown}");
    assert_eq!(home.read(".claude/settings.json"), MINE);
    assert!(shown.contains("as it was before setup"), "{shown}");
    let state = home.read(".claude.json");
    assert!(
        state.contains("other") && !state.contains("doodle"),
        "{state}"
    );
    assert!(!home.0.join(".claude/skills").exists());
    assert!(!home.support().exists(), "something was left: {shown}");
}

#[test]
fn a_settings_file_that_was_not_there_goes_again() {
    let home = Home::new("absent");
    let machine = home.machine("0.1.0");
    assert_eq!(set_up(&machine, "y\n").0, Ok(true));
    assert!(home.settings().exists());
    assert_eq!(take_out(&machine, "y\ny\n").0, Ok(true));
    assert!(!home.settings().exists());
}

#[test]
fn no_means_nothing_changes() {
    let home = Home::new("no");
    home.write_settings(MINE);
    let machine = home.machine("0.1.0");
    for answer in ["n\n", "", "maybe\n"] {
        let (done, shown) = set_up(&machine, answer);
        assert_eq!(done, Ok(false), "{shown}");
        assert_eq!(home.read(".claude/settings.json"), MINE);
        assert!(!home.0.join(".claude.json").exists());
        assert!(!machine.record().exists());
        assert!(!machine.models().exists());
    }
}

#[test]
fn an_update_points_at_the_new_version_and_still_undoes_to_the_start() {
    let home = Home::new("update");
    home.write_settings(MINE);
    assert_eq!(set_up(&home.machine("0.1.0"), "y\n").0, Ok(true));
    let newer = home.machine("0.2.0");
    assert_eq!(set_up(&newer, "y\n").0, Ok(true));
    let settings = home.read(".claude/settings.json");
    assert!(
        settings.contains("bin/0.2.0/") && !settings.contains("bin/0.1.0/"),
        "{settings}"
    );
    assert!(home.read(".claude.json").contains("bin/0.2.0/"));
    assert!(
        !home.support().join("bin/0.1.0").exists(),
        "the old program stayed"
    );
    assert_eq!(take_out(&newer, "y\ny\n").0, Ok(true));
    assert_eq!(home.read(".claude/settings.json"), MINE);
}

#[test]
fn what_the_person_changed_since_is_kept_and_it_says_why_it_is_not_exact() {
    let home = Home::new("edited");
    home.write_settings(MINE);
    let machine = home.machine("0.1.0");
    assert_eq!(set_up(&machine, "y\n").0, Ok(true));
    let edited = home.read(".claude/settings.json").replace("opus", "sonnet");
    home.write_settings(&edited);
    let (done, shown) = take_out(&machine, "y\nn\n");
    assert_eq!(done, Ok(true), "{shown}");
    assert_eq!(
        home.read(".claude/settings.json"),
        MINE.replace("opus", "sonnet")
    );
    assert!(shown.contains("changed after setup"), "{shown}");
    // Models were kept, and so were the copies.
    assert!(machine.models().exists());
    assert!(machine.backups().exists());
    assert!(!machine.bin().exists());
}

#[test]
fn broken_settings_stop_setup_before_anything_changes() {
    let home = Home::new("broken");
    home.write_settings("{ \"model\": ");
    let machine = home.machine("0.1.0");
    let (done, _) = set_up(&machine, "y\n");
    assert!(done.is_err_and(|why| why.contains("not whole JSON")));
    assert_eq!(home.read(".claude/settings.json"), "{ \"model\": ");
    assert!(!home.0.join(".claude.json").exists());
    assert!(!home.0.join(".claude/skills").exists());
}

#[test]
fn settings_broken_after_setup_are_not_touched() {
    let home = Home::new("broke-later");
    let machine = home.machine("0.1.0");
    assert_eq!(set_up(&machine, "y\n").0, Ok(true));
    home.write_settings("{ oops");
    let (_, shown) = take_out(&machine, "y\ny\n");
    assert_eq!(home.read(".claude/settings.json"), "{ oops");
    assert!(shown.contains("Take out by hand"), "{shown}");
}

#[test]
fn somebody_elses_server_of_our_name_stops_setup() {
    let home = Home::new("theirs");
    let theirs = "{\"mcpServers\": {\"doodle-with-me\": {\"command\": \"/opt/theirs\"}}}";
    assert!(fs::write(home.0.join(".claude.json"), theirs).is_ok());
    let machine = home.machine("0.1.0");
    let (done, _) = set_up(&machine, "y\n");
    assert!(done.is_err_and(|why| why.contains("isn't ours")));
    assert_eq!(home.read(".claude.json"), theirs);
    assert_eq!(take_out(&machine, "y\n").0, Ok(true));
    assert_eq!(home.read(".claude.json"), theirs);
}

#[test]
fn a_linked_settings_file_stays_a_link() {
    let home = Home::new("linked");
    assert!(fs::create_dir_all(home.0.join("dotfiles")).is_ok());
    assert!(fs::create_dir_all(home.0.join(".claude")).is_ok());
    let real = home.0.join("dotfiles/settings.json");
    assert!(fs::write(&real, MINE).is_ok());
    assert!(std::os::unix::fs::symlink(&real, home.settings()).is_ok());
    let machine = home.machine("0.1.0");
    assert_eq!(set_up(&machine, "y\n").0, Ok(true));
    assert!(home.settings().is_symlink());
    assert!(home.read("dotfiles/settings.json").contains("\"hook\""));
    assert_eq!(take_out(&machine, "y\ny\n").0, Ok(true));
    assert!(home.settings().is_symlink());
    assert_eq!(home.read("dotfiles/settings.json"), MINE);
}

fn save_call(project: &Path, number: u32) {
    let call = project.join(format!(".doodle-with-me/call-{number}"));
    assert!(fs::create_dir_all(&call).is_ok());
    assert!(fs::write(call.join("words.jsonl"), "hello").is_ok());
    assert!(fs::write(project.join(".doodle-with-me/.gitignore"), "*\n").is_ok());
}

#[test]
fn calls_are_listed_and_the_picked_ones_deleted() {
    let home = Home::new("calls");
    let project = home.0.join("project");
    for number in [1, 2, 10] {
        save_call(&project, number);
    }
    let (done, shown) = typed("1 3\n", |talk| calls::run(&project, talk));
    assert!(done.is_err(), "{shown}");
    assert_eq!(
        calls::saved(&project).len(),
        3,
        "a wrong number deletes nothing"
    );
    let (done, shown) = typed("\n", |talk| calls::run(&project, talk));
    assert!(done.is_ok() && calls::saved(&project).len() == 3, "{shown}");
    let (done, shown) = typed("1 10\n", |talk| calls::run(&project, talk));
    assert!(done.is_ok(), "{shown}");
    assert_eq!(calls::saved(&project).len(), 1);
    assert!(typed("2\n", |talk| calls::run(&project, talk)).0.is_ok());
    assert!(!project.join(".doodle-with-me").exists());
}

#[test]
fn remove_asks_before_deleting_saved_calls() {
    let home = Home::new("keep-calls");
    let machine = home.machine("0.1.0");
    assert_eq!(set_up(&machine, "y\n").0, Ok(true));
    save_call(&machine.project, 1);
    let (_, shown) = take_out(&machine, "y\nn\nn\n");
    assert!(shown.contains("saved call"), "{shown}");
    assert_eq!(calls::saved(&machine.project).len(), 1);
}

#[test]
fn the_default_microphone_and_speaker_are_found() {
    let report = r#"{"SPAudioDataType":[{"_items":[
        {"_name":"Screen","coreaudio_default_audio_output_device":"spaudio_yes"},
        {"_name":"Webcam","coreaudio_default_audio_input_device":"spaudio_yes"}]}]}"#;
    assert_eq!(
        check::devices(report),
        (Some("Webcam".to_owned()), Some("Screen".to_owned()))
    );
    assert_eq!(check::devices("nonsense"), (None, None));
}

#[test]
fn an_address_is_given_when_no_program_may_be_started_and_all_of_it_goes_again() {
    let home = Home::new("http");
    home.write_settings(MINE);
    let first = home.machine("0.1.0");
    let (done, shown) = typed("y\n", |talk| install::setup(&first, talk, true));
    assert_eq!(done, Ok(true), "{shown}");
    assert!(
        shown.contains("http://127.0.0.1:") && shown.contains("LaunchAgents"),
        "{shown}"
    );

    let token = fs::read_to_string(home.support().join("token")).unwrap_or_default();
    assert_eq!(token.len(), 64);
    let mode = fs::metadata(home.support().join("token")).map(|found| found.permissions().mode());
    assert_eq!(mode.ok().map(|mode| mode & 0o777), Some(0o600));
    let state = home.read(".claude.json");
    assert!(
        state.contains("\"type\": \"http\"") && state.contains(&token),
        "{state}"
    );
    assert!(!state.contains("\"command\""), "{state}");
    // The secret is in a file, not in what every program can read about a process.
    let login = home.read("Library/LaunchAgents/io.github.phanshiyu.doodle-with-me.plist");
    assert!(
        login.contains("bin/0.1.0/doodle-with-me") && !login.contains(&token),
        "{login}"
    );
    // Cutting in works as it does for everybody else.
    assert!(
        home.read(".claude/settings.json")
            .contains("bin/0.1.0/doodle-with-me")
    );

    // An update keeps the address and the secret, without being told again.
    let second = home.machine("0.2.0");
    assert_eq!(set_up(&second, "y\n").0, Ok(true));
    assert_eq!(home.read(".claude.json"), state);
    let login = home.read("Library/LaunchAgents/io.github.phanshiyu.doodle-with-me.plist");
    assert!(
        login.contains("bin/0.2.0/") && !login.contains("bin/0.1.0/"),
        "{login}"
    );
    assert!(home.0.join("stand-in/running").exists());

    let (done, shown) = take_out(&second, "y\ny\n");
    assert_eq!(done, Ok(true), "{shown}");
    assert_eq!(home.read(".claude/settings.json"), MINE);
    assert!(!home.read(".claude.json").contains("doodle"));
    assert!(!home.0.join("stand-in/running").exists(), "it still runs");
    assert!(
        fs::read_dir(home.0.join("Library/LaunchAgents"))
            .is_ok_and(|mut left| left.next().is_none())
    );
    assert!(!home.support().exists());
}
