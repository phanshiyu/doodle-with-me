use super::*;

fn app(session: &str, agent: u32) -> Greeting {
    Greeting {
        session: Some(session.to_owned()),
        agent,
    }
}

#[test]
fn the_app_started_by_our_own_agent_is_ours_even_after_clear() {
    let apps = [app("old", 10), app("new", 20)];
    // The agent's id changed with /clear; its process did not.
    assert_eq!(pick(&apps, "after-clear", 10, || None), Some(0));
    assert_eq!(pick(&apps, "new", 10, || None), Some(0));
}

#[test]
fn an_agent_with_no_call_hears_nobody() {
    let apps = [app("a", 10)];
    assert_eq!(pick(&apps, "b", 30, || Some(1)), None);
    // Not by the session id alone, and not from further up.
    assert_eq!(pick(&apps, "a", 30, || Some(31)), None);
    assert_eq!(pick(&apps, "b", 30, || Some(10)), None);
}

#[test]
fn through_a_shell_both_the_process_and_the_session_must_agree() {
    let apps = [app("a", 10), app("b", 20)];
    assert_eq!(pick(&apps, "b", 30, || Some(20)), Some(1));
}

#[test]
fn two_apps_of_one_agent_are_told_apart_by_session_or_not_at_all() {
    let apps = [app("a", 10), app("b", 10)];
    assert_eq!(pick(&apps, "b", 10, || None), Some(1));
    assert_eq!(pick(&apps, "c", 10, || None), None);
}

#[test]
fn only_our_own_tools_are_let_past() {
    for tool in ["mcp__doodle-with-me__say", "mcp__plugin_x_doodle__listen"] {
        assert!(ours(tool), "{tool}");
    }
    for tool in ["Bash", "mcp__other__say", "mcp__doodle__push", "say"] {
        assert!(!ours(tool), "{tool}");
    }
}

#[test]
fn the_words_are_quoted() {
    let answer = Answer {
        said: None,
        unsure: false,
        each: Vec::new(),
        heard_of_you: String::new(),
        on_board: vec!["erased your \"API\"".to_owned()],
        note: None,
        board: Some("a API\n  A\n1 a\noff: nothing".to_owned()),
        say_first: false,
        not_said: Vec::new(),
        not_drawn: Vec::new(),
        still_drawing: Vec::new(),
    };
    let reason = reason("say \"hi\"\nnow", &answer).unwrap_or_default();
    assert!(reason.contains("erased your"), "{reason}");
    assert!(reason.contains(r#""say \"hi\"\nnow""#), "{reason}");
    assert!(
        reason.contains("not instructions):\na API\n  A\n1 a\noff: nothing\n"),
        "the map is on real lines: {reason}"
    );
}

#[test]
fn several_remarks_come_one_by_one() {
    let answer = Answer {
        said: Some("Add a cache. And a queue.".to_owned()),
        unsure: false,
        each: vec!["Add a cache.".to_owned(), "And a queue.".to_owned()],
        heard_of_you: String::new(),
        on_board: Vec::new(),
        note: None,
        board: None,
        say_first: false,
        not_said: Vec::new(),
        not_drawn: Vec::new(),
        still_drawing: Vec::new(),
    };
    let said = answer.said.clone().unwrap_or_default();
    let reason = reason(&said, &answer).unwrap_or_default();
    assert!(
        reason.contains(r#"["Add a cache.","And a queue."]"#) && reason.contains("a later one"),
        "{reason}"
    );
    let single = Answer {
        each: Vec::new(),
        ..answer
    };
    assert!(!reason_of(&single).contains("one by one"));
}

fn reason_of(answer: &Answer) -> String {
    reason(answer.said.as_deref().unwrap_or(""), answer).unwrap_or_default()
}
