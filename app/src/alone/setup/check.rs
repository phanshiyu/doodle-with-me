//! `doodle-with-me check`: tries everything a call needs and says what is wrong in plain words.

use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crate::domain::home::LOG;
use crate::infra::speech;

use super::claude::Server;
use super::files;
use super::install::{espeak, needs_espeak, our_server};
use super::local;
use super::settings;
use super::{Machine, Talk};

/// How long the server is given to answer.
const ANSWER: Duration = Duration::from_secs(10);

type Found = Result<String, String>;

/// Starts the server as Claude Code would and asks it for its name.
fn answers(server: &Server) -> Result<(), String> {
    let mut child = Command::new(&server.command)
        .args(&server.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("it can't be started: {error}"))?;
    let hello = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}"#;
    let mut input = child.stdin.take().ok_or("it has no input")?;
    let output = child.stdout.take().ok_or("it has no output")?;
    let (found, answer) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        BufReader::new(output).read_line(&mut line).ok();
        found.send(line).ok();
    });
    let wrote = writeln!(input, "{hello}");
    let answered = answer.recv_timeout(ANSWER);
    // The end of its input is how it is told to go.
    drop(input);
    child.wait().ok();
    let line = answered.map_err(|_| "it didn't answer")?;
    if wrote.is_ok() && line.contains("\"result\"") {
        Ok(())
    } else {
        Err("it didn't answer as a tool server".to_owned())
    }
}

fn tools(machine: &Machine) -> Found {
    let record = files::load(&machine.record()).ok().flatten();
    let server = machine
        .claude
        .server()?
        .filter(|server| our_server(machine, server, record.as_ref()))
        .ok_or("Claude Code doesn't have them. Run setup.")?;
    if !server.url.is_empty() {
        local::answers(&server)?;
        return Ok(format!(
            "Claude Code has them, and they answer at {}",
            server.url
        ));
    }
    if !Path::new(&server.command).is_file() {
        return Err(format!("{} is gone. Run setup again.", server.command));
    }
    answers(&server)?;
    Ok("Claude Code has them, and they answer".to_owned())
}

fn hook(machine: &Machine) -> Found {
    let path = machine.claude.settings();
    let text = files::read(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?
        .unwrap_or_default();
    let program = machine.program.to_string_lossy();
    if !settings::installed(&text, &program) {
        return Err(format!("it isn't in {}. Run setup.", path.display()));
    }
    if settings::hooks_off(&text) {
        return Err(format!(
            "{} has \"disableAllHooks\": true, so you can't cut in",
            path.display()
        ));
    }
    let mut child = Command::new(&machine.program)
        .arg("hook")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("it can't be run: {error}"))?;
    if let Some(mut input) = child.stdin.take() {
        writeln!(
            input,
            r#"{{"session_id":"check","hook_event_name":"PreToolUse","tool_name":"Read"}}"#
        )
        .ok();
    }
    let done = child
        .wait()
        .map_err(|error| format!("it didn't finish: {error}"))?;
    if done.success() {
        Ok("in place, and it runs".to_owned())
    } else {
        Err("it failed when run".to_owned())
    }
}

fn skill(machine: &Machine) -> Found {
    if machine.claude.skill().is_file() {
        Ok("in place".to_owned())
    } else {
        Err("missing. Run setup.".to_owned())
    }
}

/// The voice the person chose at setup, if they did.
fn chosen_voice(machine: &Machine) -> Option<String> {
    files::load(&machine.record())
        .ok()
        .flatten()
        .and_then(|record| record.voice)
}

/// Loads the models, has the voice say a few words, and plays them.
fn voice(machine: &Machine) -> Found {
    let file = std::env::temp_dir().join(format!("doodle-check-{}.wav", std::process::id()));
    let chosen = chosen_voice(machine);
    let mut job = vec![OsStr::new("--check"), OsStr::new("--say"), file.as_os_str()];
    if let Some(voice) = &chosen {
        job.extend([OsStr::new("--voice"), OsStr::new(voice)]);
    }
    let loaded = speech::tend(&machine.speech(), &machine.models(), &job)
        .map_err(|error| format!("cannot run the speech program: {error}"));
    let said = loaded.and_then(|loaded| {
        if !loaded {
            return Err("they didn't load or couldn't speak; the lines above say which".to_owned());
        }
        let played = Command::new("/usr/bin/afplay").arg(&file).status();
        if played.is_ok_and(|status| status.success()) {
            Ok("loaded, and you should have heard \"Doodle with me\"".to_owned())
        } else {
            Err("loaded, but the speaker wouldn't play".to_owned())
        }
    });
    // It may not have been made.
    std::fs::remove_file(&file).ok();
    said
}

/// The names of the default microphone and speaker, from what macOS says about its sound devices.
pub(super) fn devices(report: &str) -> (Option<String>, Option<String>) {
    let report: serde_json::Value = serde_json::from_str(report).unwrap_or_default();
    let all: Vec<&serde_json::Value> = report
        .get("SPAudioDataType")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|group| group.get("_items")?.as_array())
        .flatten()
        .collect();
    let chosen = |mark: &str| {
        all.iter()
            .find(|device| device.get(mark).and_then(|v| v.as_str()) == Some("spaudio_yes"))
            .and_then(|device| device.get("_name")?.as_str())
            .map(str::to_owned)
    };
    (
        chosen("coreaudio_default_audio_input_device"),
        chosen("coreaudio_default_audio_output_device"),
    )
}

fn sound() -> (Found, Found) {
    let report = Command::new("/usr/sbin/system_profiler")
        .args(["SPAudioDataType", "-json"])
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .unwrap_or_default();
    let (input, output) = devices(&report);
    let microphone = input.map(|name| {
        format!(
            "{name}. The browser asks to use it when you press Join, which we can't try from here"
        )
    });
    (
        microphone.ok_or_else(|| "macOS shows no microphone. Plug one in.".to_owned()),
        output.ok_or_else(|| "macOS shows no speaker or headphones".to_owned()),
    )
}

/// How many of the log's last warnings `check` prints.
const WARNINGS: usize = 5;

/// The last warnings and errors of the log, newest last, read from the older file and the newer.
pub(super) fn warnings(logs: &Path, most: usize) -> Vec<String> {
    let read = |name: String| std::fs::read_to_string(logs.join(name)).unwrap_or_default();
    let both = format!("{}{}", read(format!("{LOG}.1")), read(LOG.to_owned()));
    let found: Vec<&str> = both
        .lines()
        .filter(|line| line.contains(" WARN ") || line.contains(" ERROR "))
        .collect();
    let from = found.len().saturating_sub(most);
    found
        .get(from..)
        .unwrap_or_default()
        .iter()
        .map(|line| (*line).to_owned())
        .collect()
}

/// Names the log, and says what it last complained about.
fn log(machine: &Machine, talk: &mut Talk<'_>) {
    let path = machine.logs.join(LOG);
    if !path.is_file() {
        talk.say(&format!(
            "log      nothing is written yet; it will be {}",
            path.display()
        ));
        return;
    }
    let last = warnings(&machine.logs, WARNINGS);
    if last.is_empty() {
        talk.say(&format!("log      {}: no warnings", path.display()));
        return;
    }
    talk.say(&format!("log      {}: the last warnings", path.display()));
    for line in last {
        talk.say(&format!("           {line}"));
    }
}

pub(super) fn run(machine: &Machine, talk: &mut Talk<'_>) -> bool {
    let mut all = true;
    let mut report = |talk: &mut Talk<'_>, what: &str, found: Found| match found {
        Ok(fine) => talk.say(&format!("ok       {what}: {fine}")),
        Err(wrong) => {
            all = false;
            talk.say(&format!("PROBLEM  {what}: {wrong}"));
        }
    };
    let (microphone, speaker) = sound();
    report(talk, "microphone", microphone);
    report(talk, "speaker", speaker);
    if needs_espeak(chosen_voice(machine).as_deref()) {
        report(
            talk,
            "espeak-ng",
            espeak()
                .then(|| "found".to_owned())
                .ok_or_else(|| "missing: brew install espeak-ng".to_owned()),
        );
    }
    report(talk, "Claude Code", machine.claude.version());
    report(talk, "tools", tools(machine));
    report(talk, "hook", hook(machine));
    report(talk, "skill", skill(machine));
    talk.out.flush().ok();
    report(talk, "speech models", voice(machine));
    log(machine, talk);
    all
}
