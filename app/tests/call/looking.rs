//! The agent draws, looks, and hears what the person did to the board.

use serde_json::{Value, json};

use crate::mcp::{Mcp, Scratch, pause};
use crate::page::Page;
use crate::scenes::{NOD, NOT_THERE, QUEUE, STOP_THAT, app, call, hook, number};
use crate::speech::FADES;

/// A PNG's first bytes, in base64: the signature and a header saying 8 by 8.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAI";
/// Another, saying 9 by 9.
const OTHER: &str = "iVBORw0KGgoAAAANSUhEUgAAAAkAAAAJ";

/// Plays the page drawing everything in a `say`: each mark as an element, then finished.
fn draw(page: &Page, say: &Value) {
    let mut elements = Vec::new();
    let mut finished = Vec::new();
    let strokes = say.get("strokes").and_then(Value::as_array);
    for stroke in strokes.into_iter().flatten() {
        let Some(mark) = stroke.get("mark") else {
            continue;
        };
        finished.extend(mark.get("shape").cloned());
        let kind = match mark.get("kind").and_then(Value::as_str) {
            Some("arrow") => "arrow",
            _ => "rectangle",
        };
        let id = mark.get("shape").cloned().unwrap_or_default();
        let mut element = mark.clone();
        if let Some(map) = element.as_object_mut() {
            map.insert("id".into(), id.clone());
            map.insert("type".into(), json!(kind));
            map.insert("version".into(), json!(1));
            for (field, end) in [("startBinding", "from"), ("endBinding", "to")] {
                if let Some(end) = mark.get(end) {
                    map.insert(field.into(), json!({ "elementId": end }));
                }
            }
        }
        elements.push(element);
        let label = mark.get("label").and_then(Value::as_str).unwrap_or("");
        if !label.is_empty() {
            let text_id = format!("{}-label", id.as_str().unwrap_or(""));
            elements.push(json!({
                "id": text_id, "type": "text", "version": 1, "containerId": id,
                "text": label, "fontSize": 28, "x": mark.get("x"), "y": mark.get("y"),
                "width": 60, "height": 35,
            }));
        }
    }
    page.send(&json!({ "type": "drawn", "changed": elements, "removed": [] }));
    let sentence = say.get("sentence").cloned().unwrap_or_default();
    page.send(&json!({
        "type": "progress", "sentence": sentence, "played_ms": 60_000, "finished": finished,
    }));
    page.send(&json!({ "type": "played", "sentence": sentence }));
}

fn map(look: &Value) -> &str {
    look.get("map").and_then(Value::as_str).unwrap_or_default()
}

/// What the map says is wrong: its last line.
fn off(look: &Value) -> &str {
    map(look).lines().last().unwrap_or_default()
}

/// The picture in a tool's answer, if one came.
fn picture(response: &Value) -> Option<&str> {
    let content = response.pointer("/result/content")?.as_array()?;
    let image = content
        .iter()
        .find(|block| block.get("type") == Some(&json!("image")))?;
    assert_eq!(image.get("mimeType"), Some(&json!("image/png")));
    image.get("data")?.as_str()
}

fn said(response: &Value) -> Value {
    crate::mcp::answered(response)
}

/// The person's red box over the middle of the agent's first.
fn cover(page: &Page, mark: &Value) {
    let at = |field: &str| mark.get(field).and_then(Value::as_i64).unwrap_or(0);
    page.send(&json!({ "type": "shapes", "removed": [], "changed": [{
        "id": "mine", "type": "rectangle", "version": 2, "backgroundColor": "#ffc9c9",
        "x": at("x").saturating_sub(20), "y": at("y").saturating_sub(20),
        "width": at("width").saturating_add(40), "height": at("height").saturating_add(40),
    }] }));
}

pub(crate) fn the_board_is_seen() -> Option<()> {
    let scratch = Scratch::new("look");
    let mut mcp = Mcp::start(scratch.app(&app(), "a"))?;
    mcp.hello();
    let (mut page, host, cookie) = call(&mut mcp, &scratch, 0)?;

    // It draws, and `look` waits for the pen.
    let drawn = mcp.tool(
        "say",
        &json!({ "text": "An API and a queue.", "draw": [
            { "kind": "box", "label": "API" },
            { "kind": "box", "label": "Queue" },
            { "kind": "arrow", "from": "API", "to": "Queue" },
        ] }),
    );
    assert_eq!(mcp.result(drawn).get("queued"), Some(&json!(true)));
    let say = page.message("say");
    let looked = mcp.tool("look", &json!({}));
    draw(&page, &say);
    let seen = mcp.result(looked);
    assert_eq!(
        map(&seen),
        "a API\nb Queue\n  A B\n1 a b\narrows: a>b\noff: nothing"
    );
    assert_eq!(seen.get("note"), None);

    // The person covers a box. What they did comes with their words, and `look` reports it.
    let mark = say.pointer("/strokes/0/mark").cloned().unwrap_or_default();
    cover(&page, &mark);
    let listen = mcp.tool("listen", &json!({}));
    page.say(QUEUE, 700);
    let heard = mcp.result(listen);
    assert_eq!(heard.get("said"), Some(&json!("Add a queue.")));
    let did = heard
        .get("on_board")
        .map(Value::to_string)
        .unwrap_or_default();
    assert!(did.contains("drew a box"), "{heard}");

    // A close-up with a picture asks the page for those things only.
    let looked = mcp.tool(
        "look",
        &json!({ "picture": true, "at": "API", "since": "last" }),
    );
    let asked = page.message("look");
    assert!(asked.get("parts").is_some(), "{asked}");
    let id = asked.get("id").cloned().unwrap_or_default();
    page.send(&json!({ "type": "picture", "id": id, "pngs": [PNG] }));
    let response = mcp.response(looked);
    assert_eq!(picture(&response), Some(PNG), "{response}");
    let seen = said(&response);
    assert!(off(&seen).contains("a/c overlap"), "{seen}");

    assert!(
        seen.get("changed")
            .map(Value::to_string)
            .unwrap_or_default()
            .contains("is new"),
        "{seen}"
    );

    // Something that is no PNG is not passed on, and a page that says nothing is not waited for.
    let looked = mcp.tool("look", &json!({ "picture": true }));
    let id = page.message("look").get("id").cloned().unwrap_or_default();
    page.send(
        &json!({ "type": "picture", "id": id, "pngs": ["R0lGODlhAQABAAAAACwAAAAAAQABAAAC"] }),
    );
    let response = mcp.response(looked);
    assert_eq!(picture(&response), None);
    assert!(said(&response).get("note").is_some(), "{response}");
    let looked = mcp.tool("look", &json!({ "picture": true }));
    page.message("look");
    let response = mcp.response(looked);
    assert_eq!(picture(&response), None);
    assert!(said(&response).get("note").is_some(), "{response}");

    seen_without_words(&mut mcp, &mut page);
    after_forgetting(&mut mcp, &scratch, &page);

    // A pasted image comes back to a page that reloads.
    page.send(&json!({ "type": "image", "id": "f1", "data": "data:image/png;base64,AAAA" }));
    page.send(&json!({ "type": "shapes", "removed": [], "changed": [{
        "id": "img", "type": "image", "version": 1, "fileId": "f1",
        "x": 900, "y": 600, "width": 100, "height": 80,
    }] }));
    // Wait until the app has both: the file is written once the image is kept, and a picture of
    // the board is asked for after what was sent before it.
    let asked = mcp.tool("look", &json!({ "picture": true }));
    let id = page.message("look").get("id").cloned().unwrap_or_default();
    page.send(&json!({ "type": "picture", "id": id, "pngs": [] }));
    mcp.response(asked);
    let mut reloaded = Page::socket(&host, &cookie)?;
    assert_eq!(reloaded.message("image").get("id"), Some(&json!("f1")));
    let board = reloaded.message("board").to_string();
    assert!(board.contains("\"fileId\":\"f1\""), "{board}");
    let kept = std::fs::read_to_string(
        scratch
            .0
            .join("project/.doodle-with-me/call-1/image-1.json"),
    )
    .unwrap_or_default();
    assert!(kept.contains("data:image/png;base64,AAAA"), "{kept}");
    mcp.finish();
    Some(())
}

/// A letter stands for a name only once that name has arrived: an answer the agent gave up on, or
/// a memory that was cut, means the names go again.
pub(crate) fn names_go_again_until_they_arrive() -> Option<()> {
    let scratch = Scratch::new("letters");
    let mut mcp = Mcp::start(scratch.app(&app(), "a"))?;
    mcp.hello();
    let (mut page, _, _) = call(&mut mcp, &scratch, 0)?;
    let drawn = mcp.tool(
        "say",
        &json!({ "text": "An API and a queue.", "draw": [
            { "kind": "box", "label": "API" },
            { "kind": "box", "label": "Queue" },
        ] }),
    );
    mcp.response(drawn);
    let said = page.message("say");
    draw(&page, &said);
    let look = |mcp: &mut Mcp| {
        let asked = mcp.tool("look", &json!({}));
        let seen = mcp.result(asked);
        (asked, map(&seen).to_owned())
    };
    let named = "a API\nb Queue\n";
    let known = "  A B\n1 a b\noff: nothing";
    let cancel = |mcp: &mut Mcp, id: u64| {
        mcp.write(&format!(
            r#"{{"jsonrpc":"2.0","method":"notifications/cancelled","params":{{"requestId":{id}}}}}"#
        ));
    };

    let (first, seen) = look(&mut mcp);
    assert_eq!(seen, format!("{named}{known}"));
    assert_eq!(look(&mut mcp).1, known, "said once");
    // The answer crossed a cancel: it was never read.
    cancel(&mut mcp, first);
    assert_eq!(look(&mut mcp).1, format!("{named}{known}"));

    // A letter works wherever a name does, and what comes of it is said in names.
    let moved = mcp.tool(
        "say",
        &json!({ "text": "Over here.", "draw": [{ "kind": "move", "target": "b", "below": "a" }] }),
    );
    let moved = mcp.result(moved);
    assert!(moved.to_string().contains("Queue"), "{moved}");
    let said = page.message("say");
    draw(&page, &said);
    let known = "  A\n1 a\n2 b\noff: nothing";
    assert_eq!(look(&mut mcp).1, known);

    // Its memory is cut: the board comes with the names, and goes again if that is lost.
    let start = json!({ "session_id": "a", "hook_event_name": "SessionStart", "source": "clear" });
    let mut command = std::process::Command::new(app());
    command.env("TMPDIR", scratch.0.join("tmp"));
    assert_eq!(crate::agent::hook(command, &start.to_string()), "");
    pause(300);
    let listen = mcp.tool("listen", &json!({}));
    page.say(QUEUE, 600);
    let heard = mcp.result(listen);
    let board = heard.get("board_now").and_then(Value::as_str);
    assert_eq!(board, Some(format!("{named}{known}").as_str()), "{heard}");
    assert_eq!(look(&mut mcp).1, known);
    cancel(&mut mcp, listen);
    assert_eq!(look(&mut mcp).1, format!("{named}{known}"));
    mcp.finish();
    Some(())
}

/// They draw while the agent is talking: the next `say` tells it, once, and if that answer never
/// arrives it is told later.
pub(crate) fn told_between_says() -> Option<()> {
    let scratch = Scratch::new("between");
    let mut mcp = Mcp::start(scratch.app(&app(), "a"))?;
    mcp.hello();
    let (mut page, _, _) = call(&mut mcp, &scratch, 0)?;
    let sentence = |label: &str| json!({ "text": "And this goes on the board.", "draw": [{ "kind": "box", "label": label }] });
    let first = mcp.tool("say", &sentence("API"));
    let first = mcp.result(first);
    assert_eq!(first.get("on_board"), None, "{first}");
    let said = page.message("say");
    draw(&page, &said);
    let mark = said.pointer("/strokes/0/mark").cloned().unwrap_or_default();
    cover(&page, &mark);
    // Until the app has read what the page sent: a picture asked for afterwards comes back.
    let looked = mcp.tool("look", &json!({}));
    mcp.response(looked);

    let second = mcp.tool("say", &sentence("Queue"));
    let second = mcp.result(second);
    assert_eq!(second.get("queued"), Some(&json!(true)));
    let did = second
        .get("on_board")
        .map(Value::to_string)
        .unwrap_or_default();
    assert!(did.contains("drew a box"), "{second}");
    assert!(!did.contains("Queue"), "none of it is the pen's: {second}");
    let said = page.message("say");
    draw(&page, &said);
    let listen = mcp.tool("listen", &json!({}));
    page.say(QUEUE, 600);
    let heard = mcp.result(listen);
    assert_eq!(heard.get("on_board"), None, "{heard}");

    page.send(&json!({ "type": "shapes", "removed": [], "changed": [{
        "id": "later", "type": "ellipse", "version": 1, "x": 900, "y": 700,
        "width": 100, "height": 80,
    }] }));
    let looked = mcp.tool("look", &json!({}));
    mcp.response(looked);
    let lost = mcp.tool("say", &sentence("Store"));
    mcp.write(&format!(
        r#"{{"jsonrpc":"2.0","method":"notifications/cancelled","params":{{"requestId":{lost}}}}}"#
    ));
    let said = page.message("say");
    draw(&page, &said);
    let listen = mcp.tool("listen", &json!({}));
    page.say(QUEUE, 600);
    let heard = mcp.result(listen);
    let did = heard
        .get("on_board")
        .map(Value::to_string)
        .unwrap_or_default();
    assert!(did.contains("drew a circle"), "{heard}");
    mcp.finish();
    Some(())
}

/// A drawing with nothing said: the picture goes along when words can't describe it, and a cut-in
/// during `look` comes back from it.
fn seen_without_words(mcp: &mut Mcp, page: &mut Page) {
    let scribble: Vec<Value> = (0..40)
        .map(|i: i32| {
            let x = i.saturating_mul(3);
            json!([x, if i % 2 == 0 { 0 } else { 30 }])
        })
        .collect();
    page.send(&json!({ "type": "shapes", "removed": [], "changed": [{
        "id": "pen", "type": "freedraw", "version": 1, "x": 900, "y": 200, "points": scribble,
    }] }));
    // Words can't describe it, so the app asks for a picture at once, before any words.
    let id = page.message("look").get("id").cloned().unwrap_or_default();
    page.send(&json!({ "type": "picture", "id": id, "pngs": [OTHER] }));
    let listen = mcp.tool("listen", &json!({}));
    page.say(QUEUE, 600);
    let response = mcp.response(listen);
    assert_eq!(picture(&response), Some(OTHER), "{response}");
    assert!(
        said(&response).to_string().contains("drawing by hand"),
        "{response}"
    );

    // The person cuts in while `look` waits for the pen: it returns their words.
    let drawn = mcp.tool(
        "say",
        &json!({ "text": "And a store goes here now.", "draw": [{ "kind": "box", "label": "Store" }] }),
    );
    assert_eq!(mcp.result(drawn).get("queued"), Some(&json!(true)));
    page.message("say");
    let looked = mcp.tool("look", &json!({}));
    page.say(STOP_THAT, 600);
    let number = page
        .message("stop")
        .get("sentence")
        .cloned()
        .unwrap_or_default();
    page.send(&json!({ "type": "stopped", "sentence": number, "played_ms": 100, "finished": [] }));
    let cut = mcp.result(looked);
    assert_eq!(cut.get("cut_in"), Some(&json!(true)), "{cut}");
    assert_eq!(cut.get("said"), Some(&json!("Stop that.")), "{cut}");
    // The box it had not drawn is gone and said once. After that `look` leaves it out, unless it
    // is asked for what isn't there.
    assert_eq!(cut.get("not_drawn"), Some(&json!(["\"Store\""])), "{cut}");
    let looked = mcp.tool("look", &json!({}));
    let seen = mcp.result(looked);
    assert!(!off(&seen).contains("Store"), "{seen}");
    let looked = mcp.tool("look", &json!({ "not_there": true }));
    let seen = mcp.result(looked);
    assert!(off(&seen).starts_with("off: \"Store\" not there"), "{seen}");
}

/// The agent's memory is compacted: the hook tells the app, and the next thing handed over
/// begins with the whole board, once. So the agent can answer about what it drew before.
fn after_forgetting(mcp: &mut Mcp, scratch: &Scratch, page: &Page) {
    let start = json!({
        "session_id": "a", "hook_event_name": "SessionStart", "source": "compact",
    });
    let mut command = std::process::Command::new(app());
    command.env("TMPDIR", scratch.0.join("tmp"));
    assert_eq!(
        crate::agent::hook(command, &start.to_string()),
        "",
        "nothing is printed"
    );
    // The words that follow take far longer to be finished than the hook\'s word takes to arrive.
    let listen = mcp.tool("listen", &json!({}));
    page.say(QUEUE, 600);
    let heard = mcp.result(listen);
    let board = heard
        .get("board_now")
        .map(Value::to_string)
        .unwrap_or_default();
    assert!(board.contains(" API\\n"), "{heard}");
    let listen = mcp.tool("listen", &json!({}));
    page.say(QUEUE, 600);
    let heard = mcp.result(listen);
    assert_eq!(heard.get("board_now"), None, "only once: {heard}");
}

/// Says a sentence that draws a box, and gets the page as far as hearing its first sound.
fn drawing(mcp: &mut Mcp, page: &mut Page, label: &str) {
    let said = mcp.tool(
        "say",
        &json!({ "text": "And this one goes right about here now.",
                 "draw": [{ "kind": "box", "label": label }] }),
    );
    assert_eq!(mcp.result(said).get("queued"), Some(&json!(true)));
    let sentence = number(&page.message("say"), "sentence");
    page.send(
        &json!({ "type": "progress", "sentence": sentence, "played_ms": 100, "finished": [] }),
    );
}

/// The person says something that stops the agent, and the page drops what was unfinished.
fn stop(page: &mut Page, phrase: usize) {
    page.say(phrase, 600);
    let sentence = number(&page.message("stop"), "sentence");
    page.send(
        &json!({ "type": "stopped", "sentence": sentence, "played_ms": 200, "finished": [] }),
    );
}

/// A sound stops the agent and turns out to be no words. A `look` doesn't wait for them.
pub(crate) fn a_stop_without_words() -> Option<()> {
    let scratch = Scratch::new("faded");
    let mut mcp = Mcp::start(scratch.app(&app(), "a"))?;
    mcp.hello();
    let (mut page, _, _) = call(&mut mcp, &scratch, 0)?;
    drawing(&mut mcp, &mut page, "API");
    page.start_saying(FADES);
    let stopped = number(&page.message("stop"), "sentence");
    page.stop_saying();
    page.send(&json!({
        "type": "stopped", "sentence": stopped, "played_ms": 100, "finished": [],
    }));
    let look = mcp.tool("look", &json!({}));
    let look = mcp.result(look);
    assert!(look.get("said").is_none(), "{look}");
    // The next one sees the board, with nothing left to wait for.
    let look = mcp.tool("look", &json!({}));
    let look = mcp.result(look);
    assert!(look.get("map").is_some(), "{look}");
    mcp.finish();
    Some(())
}

pub(crate) fn what_a_stop_takes_back() -> Option<()> {
    let scratch = Scratch::new("stop");
    let mut mcp = Mcp::start(scratch.app(&app(), "a"))?;
    mcp.hello();
    let (mut page, _, _) = call(&mut mcp, &scratch, 0)?;

    // A nod ducks and resumes; the pen has still not finished, so a later stop takes the box.
    drawing(&mut mcp, &mut page, "Queue");
    page.say(NOD, 500);
    page.message("resume");
    stop(&mut page, NOT_THERE);
    let listen = mcp.tool("listen", &json!({}));
    let heard = mcp.result(listen);
    assert_eq!(
        heard.get("not_drawn"),
        Some(&json!(["\"Queue\""])),
        "{heard}"
    );
    let looked = mcp.tool("look", &json!({}));
    let seen = mcp.result(looked);
    assert!(map(&seen).starts_with("off: "), "{seen}");

    // Words that stopped it and reached it through the hook leave `look` nothing to wait for.
    drawing(&mut mcp, &mut page, "Store");
    stop(&mut page, STOP_THAT);
    let printed = (0..100)
        .map(|_| {
            pause(100);
            hook(&scratch, "a")
        })
        .find(|printed| !printed.is_empty())
        .unwrap_or_default();
    assert!(printed.contains("Store"), "{printed}");
    let looked = mcp.tool("look", &json!({}));
    let seen = mcp.result(looked);
    assert!(
        seen.get("map").is_some() && seen.get("cut_in").is_none(),
        "{seen}"
    );

    // The hook's words have had no answer, so the next `listen` is ended once to say so.
    let listen = mcp.tool("listen", &json!({}));
    assert!(mcp.result(listen).get("answer_first").is_some());

    // A `listen` the agent gave up on gives back its picture along with its words.
    scribble(&mut page);
    let listen = mcp.tool("listen", &json!({}));
    page.say(QUEUE, 600);
    assert_eq!(picture(&mcp.response(listen)), Some(OTHER));
    mcp.write(&format!(
        r#"{{"jsonrpc":"2.0","method":"notifications/cancelled","params":{{"requestId":{listen}}}}}"#
    ));
    let listen = mcp.tool("listen", &json!({}));
    let response = mcp.response(listen);
    assert_eq!(picture(&response), Some(OTHER), "{response}");
    mcp.finish();
    Some(())
}

/// Something no words will do for, and the picture the app asks for at once.
fn scribble(page: &mut Page) {
    let points: Vec<Value> = (0..40)
        .map(|i: i32| json!([i.saturating_mul(3), if i % 2 == 0 { 0 } else { 30 }]))
        .collect();
    page.send(&json!({ "type": "shapes", "removed": [], "changed": [{
        "id": "pen", "type": "freedraw", "version": 1, "x": 900, "y": 200, "points": points,
    }] }));
    let id = page.message("look").get("id").cloned().unwrap_or_default();
    page.send(&json!({ "type": "picture", "id": id, "pngs": [OTHER] }));
}

/// A drawing with no words goes to the page at its turn, between the sentences round it, with no
/// sound and no caption. A stop takes back what it had not finished, and nothing new is drawn
/// without words.
pub(crate) fn tidying_without_words() -> Option<()> {
    let scratch = Scratch::new("silent");
    let mut mcp = Mcp::start(scratch.app(&app(), "a"))?;
    mcp.hello();
    let (mut page, _, _) = call(&mut mcp, &scratch, 0)?;

    let refused = mcp.tool(
        "say",
        &json!({ "draw": [{ "kind": "box", "label": "New" }] }),
    );
    assert!(
        mcp.response(refused)
            .to_string()
            .contains("without text only"),
        "a new thing needs words"
    );

    drawing(&mut mcp, &mut page, "Queue");
    let silent = mcp.tool(
        "say",
        &json!({ "draw": [{ "kind": "erase", "target": "Queue" }] }),
    );
    assert_eq!(mcp.result(silent).get("queued"), Some(&json!(true)));
    let after = mcp.tool("say", &json!({ "text": "So that is that." }));
    assert_eq!(mcp.result(after).get("queued"), Some(&json!(true)));

    let second = page.message("say");
    assert_eq!(second.get("length_ms"), Some(&json!(0)), "{second}");
    assert_eq!(second.get("words"), Some(&json!([])), "{second}");
    assert_eq!(second.pointer("/strokes/0/act"), Some(&json!("erase")));
    let third = page.message("say");
    assert!(number(&third, "sentence") > number(&second, "sentence"));
    assert_ne!(third.get("length_ms"), Some(&json!(0)), "{third}");

    // The person cuts in before any of it was drawn: the erasing is taken back.
    stop(&mut page, NOT_THERE);
    let listen = mcp.tool("listen", &json!({}));
    let heard = mcp.result(listen);
    assert!(
        heard
            .get("not_drawn")
            .map(Value::to_string)
            .is_some_and(|n| n.contains("erasing")),
        "{heard}"
    );
    let written =
        std::fs::read_to_string(scratch.0.join("project/.doodle-with-me/call-1/words.jsonl"))
            .unwrap_or_default();
    assert!(!written.contains(r#""text":"""#), "{written}");
    mcp.finish();
    Some(())
}

/// A change that adds a lot lays the diagram out afresh, and what is on the board goes to its new
/// place by itself, with no sound and no words.
pub(crate) fn a_fresh_layout_moves_without_words() -> Option<()> {
    let scratch = Scratch::new("afresh");
    let mut mcp = Mcp::start(scratch.app(&app(), "a"))?;
    mcp.hello();
    let (mut page, _, _) = call(&mut mcp, &scratch, 0)?;

    let small = "flowchart LR\n subgraph a [Front]\n  W[Web]\n end\n W --> S[Service]";
    let grown = "flowchart LR\n D[(Orders)]\n D --> W\n subgraph a [Front]\n  W[Web]\n end\n \
                 W --> S[Service]\n S --> Q[[Mail]]\n Q --> M[Mailer]";
    let planned = mcp.tool("plan", &json!({ "name": "d", "text": small }));
    assert_eq!(mcp.result(planned).get("laid_out_afresh"), None);
    let shown = mcp.tool(
        "say",
        &json!({ "text": "Here is the shop as it is now.",
                 "draw": [{ "kind": "show", "target": "Web" },
                          { "kind": "show", "target": "Service" }] }),
    );
    assert_eq!(mcp.result(shown).get("queued"), Some(&json!(true)));
    let first = page.message("say");
    draw(&page, &first);
    // Something of theirs stands where the diagram is about to go.
    let last = first
        .pointer("/strokes/1/mark")
        .cloned()
        .unwrap_or_default();
    let side = |key: &str| last.get(key).and_then(Value::as_i64).unwrap_or_default();
    page.send(&json!({ "type": "shapes", "removed": [], "changed": [{
        "id": "wall", "type": "rectangle", "version": 1, "backgroundColor": "#ffc9c9",
        "x": side("x").saturating_add(side("width")).saturating_add(20),
        "y": side("y").saturating_sub(2_000), "width": 300, "height": 4_000,
    }] }));
    let looked = mcp.tool("look", &json!({}));
    mcp.response(looked);

    let planned = mcp.tool("plan", &json!({ "name": "d", "text": grown }));
    let planned = mcp.result(planned);
    assert!(planned.get("laid_out_afresh").is_some(), "{planned}");
    let problems = planned
        .get("problems")
        .map(Value::to_string)
        .unwrap_or_default();
    // The plan keeps clear of their wall by itself, so there is nothing to be told about it.
    assert!(!problems.contains("lie on"), "{planned}");
    let moved = page.message("say");
    assert_eq!(moved.get("words"), Some(&json!([])), "{moved}");
    assert_eq!(moved.get("length_ms"), Some(&json!(0)), "{moved}");
    let strokes = moved
        .get("strokes")
        .map(Value::to_string)
        .unwrap_or_default();
    assert!(strokes.contains("\"act\":\"move\""), "{moved}");
    mcp.finish();
    Some(())
}
