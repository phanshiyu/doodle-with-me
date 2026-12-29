//! A long graph without areas, folded into rows.

use super::super::score;
use super::*;

/// A chain of `n` steps reading `way`, and anything more.
fn chain(way: &str, n: usize, more: &str) -> String {
    let mut text = format!("flowchart {way}\n");
    for (last, i) in (1..n).enumerate() {
        assert!(writeln!(text, "  n{last}[Step {last}] --> n{i}[Step {i}]").is_ok());
    }
    text + more
}

fn parts(book: &Book) -> Vec<(String, Rect)> {
    pieces(book)
        .iter()
        .filter(|p| p.ends.is_none() && !p.framing)
        .map(|p| (p.key.clone(), p.rect()))
        .collect()
}

fn rows(book: &Book) -> usize {
    pieces(book)
        .iter()
        .filter_map(|p| p.row)
        .max()
        .map_or(1, |last| last.saturating_add(1))
}

fn clean(book: &Book) {
    let broken = promises::broken(pieces(book), true);
    assert!(broken.is_empty(), "{broken:?}");
}

#[test]
fn a_long_chain_is_folded_into_rows_that_read_the_same_way() {
    for way in ["LR", "RL", "TB", "BT"] {
        let (book, _) = planned(&chain(way, 24, ""));
        assert!(rows(&book) > 1, "{way}");
        clean(&book);
        for arrow in pieces(&book).iter().filter(|p| p.ends.is_some()) {
            let Some([from, to]) = &arrow.ends else {
                continue;
            };
            let at = |key: &str| pieces(&book).iter().find(|p| p.key == key);
            let (Some(a), Some(b)) = (at(from), at(to)) else {
                continue;
            };
            if a.row != b.row {
                continue;
            }
            // Along the row, each step is further the way the plan reads.
            let ((ax, ay), (bx, by)) = (a.rect().centre(), b.rect().centre());
            let on = match way {
                "LR" => bx > ax,
                "RL" => bx < ax,
                "TB" => by > ay,
                _ => by < ay,
            };
            assert!(on, "{way}: {}", arrow.name);
        }
    }
}

#[test]
fn a_chain_that_fits_is_left_in_one_row() {
    for way in ["LR", "TB"] {
        let (book, _) = planned(&chain(way, 5, ""));
        assert!(pieces(&book).iter().all(|p| p.row.is_none()), "{way}");
    }
}

#[test]
fn one_more_part_leaves_a_folded_plan_where_it_is() {
    let (mut book, _) = planned(&chain("LR", 20, ""));
    let before = parts(&book);
    let folded = rows(&book);
    assert!(folded > 1);
    let more = chain("LR", 20, "  n19 --> extra[One more]\n");
    let stock = book.plan(&Scene::default(), &planning("d", &more));
    assert!(stock.is_ok_and(|s| !s.relaid));
    let after = parts(&book);
    for part in &before {
        assert!(after.contains(part), "{} moved", part.0);
    }
    assert_eq!(rows(&book), folded);
    // The arrows from row to row are laid as before, not across the parts.
    clean(&book);
}

#[test]
fn one_more_part_may_fold_a_plan_that_just_fitted() {
    let fits = (3..20)
        .take_while(|&n| rows(&planned(&chain("LR", n, "")).0) == 1)
        .last()
        .unwrap_or(3);
    let just = (3..=fits)
        .rev()
        .find(|&n| {
            let (book, _) = planned(&chain("LR", n, ""));
            score::of(pieces(&book).iter().filter(|p| !p.framing)).readable()
        })
        .unwrap_or(3);
    let (mut book, _) = planned(&chain("LR", just, ""));
    let stock = book.plan(
        &Scene::default(),
        &planning("d", &chain("LR", just.saturating_add(1), "")),
    );
    assert!(stock.is_ok_and(|s| s.relaid), "{just}");
    assert!(rows(&book) > 1);
    clean(&book);
}

#[test]
fn a_fixed_part_stays_in_its_cell_and_nothing_is_folded() {
    for way in ["LR", "TB"] {
        let plan = chain(way, 20, "  n3@{ at: \"C9\" }\n");
        let (book, _) = planned(&plan);
        let fixed = pieces(&book).iter().find(|p| p.key == "node:n3");
        assert!(
            fixed.is_some_and(|p| cells_of(p.rect()).name() == "C9"),
            "{way}"
        );
        assert!(pieces(&book).iter().all(|p| p.row.is_none()), "{way}");
    }
}

#[test]
fn a_direction_statement_folds_the_way_it_says() {
    let plan = chain("LR", 24, "  direction TB\n");
    let (book, _) = planned(&plan);
    assert!(rows(&book) > 1);
    let first = pieces(&book).iter().find(|p| p.key == "node:n0");
    let next = pieces(&book).iter().find(|p| p.key == "node:n1");
    assert!(
        first
            .zip(next)
            .is_some_and(|(a, b)| b.rect().y > a.rect().y)
    );
}
