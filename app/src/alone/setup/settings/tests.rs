use super::*;

const PROGRAM: &str =
    "/Users/a/Library/Application Support/doodle-with-me/bin/0.2.0/doodle-with-me";
const OLDER: &str = "/Users/a/Library/Application Support/doodle-with-me/bin/0.1.0/doodle-with-me";

fn ours() -> Ours {
    Ours {
        bin: PathBuf::from("/Users/a/Library/Application Support/doodle-with-me/bin"),
        recorded: None,
    }
}

/// Shapes Claude Code's settings really take.
const EMPTY: &str = "{}\n";
const PLAIN: &str = "{\n  \"model\": \"opus\",\n  \"theme\": \"dark\"\n}\n";
const BUSY: &str = r#"{
  "env": {
    "FOO": "1"
  },
  "permissions": {
    "allow": [
      "Bash(git status)",
      "mcp__other__tool"
    ],
    "deny": []
  },
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          {
            "type": "command",
            "command": "/usr/local/bin/guard \"a b\""
          }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "say done"
          }
        ]
      }
    ]
  },
  "enabledPlugins": {}
}
"#;
/// Four blanks a step, and no line at the end.
const WIDE: &str = "{\n    \"hooks\": {\n        \"SessionStart\": [\n            {\"matcher\": \"startup\", \"hooks\": [{\"type\": \"command\", \"command\": \"hi\"}]}\n        ]\n    }\n}";
/// All on one line.
const ONE_LINE: &str = r#"{"permissions":{"allow":["Read"]},"hooks":{"PreToolUse":[{"matcher":"*","hooks":[{"type":"command","command":"x"}]}]}}"#;

fn added(text: &str) -> Added {
    let added = add(text, PROGRAM, &ours());
    assert!(added.is_ok(), "{text}: {added:?}");
    added.unwrap_or_else(|_| Added {
        text: String::new(),
        permission: false,
    })
}

fn whole(text: &str) -> serde_json::Value {
    let value = serde_json::from_str(text);
    assert!(value.is_ok(), "not JSON: {text}");
    value.unwrap_or_default()
}

#[test]
fn what_is_added_comes_out_again_byte_for_byte() {
    for before in [EMPTY, PLAIN, BUSY, WIDE, ONE_LINE] {
        let after = added(before);
        assert_ne!(after.text, before);
        whole(&after.text);
        assert!(installed(&after.text, PROGRAM), "{}", after.text);
        let back = strip(&after.text, &ours(), after.permission);
        assert_eq!(back.as_deref(), Ok(before), "from {}", after.text);
    }
}

#[test]
fn what_was_there_is_still_there() {
    let after = whole(&added(BUSY).text);
    let before = whole(BUSY);
    assert_eq!(after.pointer("/env"), before.pointer("/env"));
    assert_eq!(
        after.pointer("/enabledPlugins"),
        before.pointer("/enabledPlugins")
    );
    assert_eq!(after.pointer("/hooks/Stop"), before.pointer("/hooks/Stop"));
    assert_eq!(
        after.pointer("/hooks/PreToolUse/0"),
        before.pointer("/hooks/PreToolUse/0")
    );
    assert_eq!(
        after.pointer("/hooks/PreToolUse/1/matcher"),
        Some(&"*".into())
    );
    assert_eq!(
        after.pointer("/hooks/PreToolUse/1/hooks/0/command"),
        Some(&PROGRAM.into())
    );
    assert_eq!(
        after.pointer("/hooks/SessionStart/0/matcher"),
        Some(&"compact|clear|resume|fork".into())
    );
    assert_eq!(
        after.pointer("/permissions/allow/2"),
        Some(&PERMISSION.into())
    );
}

#[test]
fn installing_twice_changes_nothing() {
    let once = added(BUSY);
    let twice = added(&once.text);
    assert_eq!(twice.text, once.text);
    assert!(!twice.permission);
}

#[test]
fn an_older_version_of_ours_is_replaced_and_nothing_else() {
    let older = add(BUSY, OLDER, &ours());
    assert!(older.is_ok());
    let older = older.map(|added| added.text).unwrap_or_default();
    let newer = added(&older);
    assert!(!newer.text.contains("0.1.0"), "{}", newer.text);
    assert_eq!(newer.text.matches(PROGRAM).count(), 2);
    // The permission was already given, so it isn't ours to take back twice.
    assert!(!newer.permission);
    assert_eq!(strip(&newer.text, &ours(), true).as_deref(), Ok(BUSY));
}

#[test]
fn a_permission_the_person_gave_is_left() {
    let mine =
        "{\n  \"permissions\": {\n    \"allow\": [\n      \"mcp__doodle-with-me\"\n    ]\n  }\n}\n";
    let after = added(mine);
    assert!(!after.permission);
    assert_eq!(
        strip(&after.text, &ours(), after.permission).as_deref(),
        Ok(mine)
    );
}

#[test]
fn a_hook_of_ours_shared_with_another_leaves_the_other() {
    let shared = format!(
        "{{\n  \"hooks\": {{\n    \"PreToolUse\": [\n      {{\n        \"matcher\": \"*\",\n        \"hooks\": [\n          {{\"type\": \"command\", \"command\": {}, \"args\": [\"hook\"]}},\n          {{\"type\": \"command\", \"command\": \"keep\"}}\n        ]\n      }}\n    ]\n  }}\n}}\n",
        quoted(OLDER)
    );
    let left = strip(&shared, &ours(), false).unwrap_or_default();
    let left = whole(&left);
    assert_eq!(
        left.pointer("/hooks/PreToolUse/0/hooks/0/command"),
        Some(&"keep".into())
    );
    assert_eq!(
        left.pointer("/hooks/PreToolUse/0/hooks")
            .and_then(|hooks| hooks.as_array())
            .map(Vec::len),
        Some(1)
    );
}

#[test]
fn another_program_with_our_name_is_not_ours() {
    let theirs = added(PLAIN)
        .text
        .replace(PROGRAM, "/opt/own/doodle-with-me");
    assert_eq!(
        strip(&theirs, &ours(), false).as_deref(),
        Ok(theirs.as_str())
    );
}

#[test]
fn broken_and_odd_files_are_left_alone() {
    for broken in ["{ \"model\": ", "{,}", "", "// hi\n{}"] {
        assert_eq!(add(broken, PROGRAM, &ours()), Err(SettingsError::NotJson));
        assert_eq!(strip(broken, &ours(), true), Err(SettingsError::NotJson));
    }
    for odd in [
        "[]",
        "{\"hooks\": []}",
        "{\"hooks\": {\"PreToolUse\": {}}}",
        "{\"permissions\": {\"allow\": \"all\"}}",
    ] {
        assert!(
            matches!(add(odd, PROGRAM, &ours()), Err(SettingsError::Odd(_))),
            "{odd}"
        );
    }
}

#[test]
fn hooks_that_are_switched_off_are_noticed() {
    assert!(hooks_off("{\"disableAllHooks\": true}"));
    assert!(!hooks_off("{\"disableAllHooks\": false}"));
    assert!(!hooks_off(PLAIN));
}
