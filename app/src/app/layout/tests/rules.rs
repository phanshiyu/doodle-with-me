//! What a diagram must be, checked from the places alone, without the app's own checks.

use std::collections::BTreeMap;

use super::{Piece, ends, note};
use crate::domain::page::Kind;
use crate::scene::{Rect, path_of};

/// Whether `inner` is held by `outer`, at whatever depth.
fn held(all: &BTreeMap<&str, &Piece>, inner: &Piece, outer: &str) -> bool {
    let mut holder = inner.holder.as_deref();
    for _ in 0..8 {
        match holder {
            Some(key) if key == outer => return true,
            Some(key) => holder = all.get(key).and_then(|p| p.holder.as_deref()),
            None => return false,
        }
    }
    false
}

/// Each rule a graph breaks: `overlap`, `holds`, `ends`, `through` and `fits`.
pub(super) fn graph(pieces: &[Piece]) -> Vec<(&'static str, String)> {
    let all: BTreeMap<&str, &Piece> = pieces.iter().map(|p| (p.key.as_str(), p)).collect();
    let parts: Vec<&Piece> = pieces
        .iter()
        .filter(|p| p.ends.is_none() && !p.framing)
        .collect();
    let arrows: Vec<&Piece> = pieces.iter().filter(|p| p.ends.is_some()).collect();
    let mut found = Vec::new();
    for (i, a) in parts.iter().enumerate() {
        for b in parts.iter().skip(i.saturating_add(1)) {
            let meant = held(&all, a, &b.key) || held(&all, b, &a.key);
            if !meant && a.rect().grown(-1.0).shared(b.rect().grown(-1.0)) > 0.0 {
                found.push(("overlap", format!("{} on {}", a.name, b.name)));
            }
        }
        if let Some(holder) = a.holder.as_deref().and_then(|k| all.get(k))
            && !holder.rect().contains(a.rect())
        {
            found.push(("holds", format!("{} not in {}", a.name, holder.name)));
        }
        if a.mark.kind != Kind::Text && !a.mark.label.is_empty() {
            let size = f64::from(a.mark.font.unwrap_or(20));
            let longest = a
                .mark
                .label
                .lines()
                .map(|l| l.chars().count())
                .max()
                .unwrap_or(0);
            let wide = f64::from(u32::try_from(longest).unwrap_or(0)) * size * 0.55;
            if wide > a.rect().width {
                found.push(("fits", format!("{}: {wide} in {}", a.name, a.rect().width)));
            }
        }
    }
    for arrow in arrows {
        let Some([from, to]) = &arrow.ends else {
            continue;
        };
        let (Some(a), Some(b), Some((first, last))) =
            (all.get(from.as_str()), all.get(to.as_str()), ends(arrow))
        else {
            found.push(("ends", arrow.name.clone()));
            continue;
        };
        if a.rect().distance(first) > 10.0 || b.rect().distance(last) > 10.0 {
            found.push((
                "ends",
                format!(
                    "{}: {first:?} {:?}, {last:?} {:?}",
                    arrow.name,
                    a.rect(),
                    b.rect()
                ),
            ));
        }
        let way = path_of(&arrow.mark);
        for part in &parts {
            // What holds an end may be crossed, and so may an area's empty room.
            let area = part.key.starts_with("area:");
            let own = part.key == a.key
                || part.key == b.key
                || held(&all, a, &part.key)
                || held(&all, b, &part.key)
                || held(&all, part, &a.key)
                || held(&all, part, &b.key);
            if !own && !area && part.rect().grown(-4.0).crossed(&way) {
                let mut what = String::new();
                note(&mut what, &format!("{} through {}", arrow.name, part.name));
                found.push(("through", what));
            }
        }
    }
    found
}

/// Participants side by side, and everything that passes below them in the order written.
pub(super) fn sequence(pieces: &[Piece]) -> Vec<String> {
    let mut found = Vec::new();
    let people: Vec<Rect> = pieces
        .iter()
        .filter(|p| p.key.starts_with("person:"))
        .map(Piece::rect)
        .collect();
    for pair in people.windows(2) {
        if let [a, b] = pair
            && a.right() > b.x
        {
            found.push(format!("people overlap: {a:?} {b:?}"));
        }
    }
    let rows: Vec<&Piece> = pieces
        .iter()
        .filter(|p| p.key.starts_with("message:") || p.key.starts_with("note:"))
        .collect();
    let below = people.iter().map(|r| r.bottom()).fold(0.0, f64::max);
    let mut last = below;
    for row in rows {
        let at = row.rect();
        if at.y < last {
            found.push(format!(
                "{} is not after the one before: {} < {last}",
                row.name, at.y
            ));
        }
        last = at.bottom();
    }
    for block in pieces.iter().filter(|p| p.key.starts_with("block:")) {
        for inside in pieces
            .iter()
            .filter(|p| p.holder.as_deref() == Some(&block.key))
        {
            let at = inside.rect();
            if at.y < block.rect().y || at.bottom() > block.rect().bottom() {
                found.push(format!("{} is not inside {}", inside.name, block.name));
            }
        }
    }
    found
}
