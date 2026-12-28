//! The page, as far as tests need one: it draws each mark as the elements the real page would and
//! reports them.

use serde_json::{Value, json};

use crate::domain::page::{Element, Kind, Mark};

use super::Scene;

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

/// Draws everything the agent has on the board and says it is finished.
pub(crate) fn draw(scene: &mut Scene) {
    let drawn = scene
        .items()
        .iter()
        .flat_map(|item| elements(&item.mark))
        .collect();
    scene.drawn(drawn, &[]);
    scene.finish_sentences(|_| true);
}
