//! The page, as far as tests need one: it draws each mark as the elements the real page would and
//! reports them.

use serde_json::{Value, json};

use crate::domain::page::{Element, Json, Kind, Mark};

use super::{Act, Scene};

pub(crate) fn element(value: Value) -> Option<Element> {
    serde_json::from_value(value).ok()
}

fn elements(mark: &Mark) -> Vec<Element> {
    let kind = match mark.kind {
        Kind::Box => "rectangle",
        Kind::Circle => "ellipse",
        Kind::Diamond => "diamond",
        Kind::Text => "text",
        Kind::Arrow => "arrow",
        Kind::Line | Kind::Ring | Kind::Path => "line",
    };
    let mut shape = json!({
        "id": mark.shape, "type": kind, "version": 1,
        "x": mark.x, "y": mark.y, "width": mark.width, "height": mark.height,
    });
    let Some(map) = shape.as_object_mut() else {
        return Vec::new();
    };
    if !mark.points.is_empty() {
        map.insert("points".into(), json!(mark.points));
    }
    for (field, end) in [("startBinding", &mark.from), ("endBinding", &mark.to)] {
        if let Some(end) = end {
            map.insert(field.into(), json!({ "elementId": end }));
        }
    }
    if mark.kind == Kind::Text {
        map.insert("text".into(), json!(mark.label));
    }
    let mut made: Vec<Element> = element(shape).into_iter().collect();
    if mark.label.is_empty() || mark.kind == Kind::Text {
        return made;
    }
    let joins = mark.kind.joins();
    // The longest line decides, as on the page.
    let longest = mark.label.lines().map(|l| l.chars().count()).max();
    let letters = i32::try_from(longest.unwrap_or(1)).unwrap_or(1).max(1);
    let full = mark.font.map_or(if joins { 20 } else { 28 }, i32::from);
    // The page writes smaller until the words fit.
    let room = match mark.kind {
        Kind::Circle => (mark.width.saturating_mul(7) / 10).saturating_sub(10),
        Kind::Diamond => (mark.width / 2).saturating_sub(10),
        Kind::Box => mark.width.saturating_sub(12),
        _ => i32::MAX,
    };
    let size = full.min(room.max(1).checked_div((letters / 2).max(1)).unwrap_or(1));
    let width = letters.saturating_mul(size) >> 1;
    // In the middle of the shape, or of the way an arrow goes.
    let (cx, cy) = if joins {
        let middle = mark.points.len().saturating_sub(1) / 2;
        let first = mark.points.get(middle).copied().unwrap_or_default();
        let next = mark
            .points
            .get(mark.points.len() / 2)
            .copied()
            .unwrap_or(first);
        (
            mark.x.saturating_add(first[0].saturating_add(next[0]) / 2),
            mark.y.saturating_add(first[1].saturating_add(next[1]) / 2),
        )
    } else {
        (
            mark.x.saturating_add(mark.width / 2),
            mark.y
                .saturating_add(if mark.titled { 26 } else { mark.height / 2 }),
        )
    };
    made.extend(element(json!({
        "id": format!("{}-label", mark.shape), "type": "text", "version": 1,
        "containerId": mark.shape, "text": mark.label, "fontSize": size,
        "x": cx.saturating_sub(width / 2), "y": cy.saturating_sub(15),
        "width": width, "height": 30,
    })));
    made
}

/// The person's shapes as the pen's changes leave them, and what is wiped.
fn adjusted(scene: &Scene) -> (Vec<Element>, Vec<String>) {
    let (mut changed, mut removed) = (Vec::new(), Vec::new());
    for pending in &scene.pending {
        let Act::Adjust { changes, .. } = &pending.act else {
            continue;
        };
        for change in changes {
            let Some(mut made) = scene.elements.get(&change.id).cloned() else {
                continue;
            };
            if change.erase {
                removed.push(change.id.clone());
                continue;
            }
            let mut set = |name: &str, value: Value| {
                if let Ok(value) = serde_json::from_value(value) {
                    made.rest.insert(name.to_owned(), value);
                }
            };
            if let Some([x, y]) = change.at {
                set("x", json!(x));
                set("y", json!(y));
            }
            if let Some([width, height]) = change.size {
                set("width", json!(width));
                set("height", json!(height));
            }
            if let Some(colour) = change.colour {
                set("backgroundColor", json!(colour));
            }
            if let Some(points) = &change.points {
                set("points", json!(points));
            }
            if let Some([from, to]) = &change.ends {
                set("startBinding", json!({ "elementId": from }));
                set("endBinding", json!({ "elementId": to }));
            }
            if let Some(text) = &change.text {
                if made.kind == "text" {
                    set("text", json!(text));
                } else {
                    let label = scene.elements.values().find(|e| {
                        matches!(e.rest.get("containerId"), Some(Json::Text(c)) if *c == change.id)
                    });
                    if let Some(mut label) = label.cloned() {
                        if let Ok(value) = serde_json::from_value(json!(text)) {
                            label.rest.insert("text".into(), value);
                            label.rest.remove("originalText");
                        }
                        changed.push(label);
                    }
                }
            }
            changed.push(made);
        }
    }
    (changed, removed)
}

/// What the page tells the app when the person drags one of the agent's things by this much, its
/// words as they were.
pub(crate) fn dragged(scene: &Scene, shape: &str, (dx, dy): (i32, i32)) -> Vec<Element> {
    scene.item(shape).map_or_else(Vec::new, |item| {
        let mut mark = item.mark.clone();
        mark.x = mark.x.saturating_add(dx);
        mark.y = mark.y.saturating_add(dy);
        elements(&mark)
    })
}

/// Draws everything the agent has on the board and says it is finished.
pub(crate) fn draw(scene: &mut Scene) {
    let (changed, removed) = adjusted(scene);
    scene.drawn(changed, &removed);
    let drawn = scene
        .items()
        .iter()
        .flat_map(|item| elements(&item.mark))
        .collect();
    scene.drawn(drawn, &[]);
    scene.finish_sentences(|_| true);
}
