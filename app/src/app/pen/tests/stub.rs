//! Two arrows from one thing to two others share a short stub at most, then part: the app gives
//! them ways of their own, or the call is refused.

use super::hard::tried;
use super::*;
use crate::scene::own;

fn at(label: &str, cell: &str) -> Want {
    thing(label, Some((Side::At, cell)))
}

fn through(from: &str, to: &str, cell: &str) -> Want {
    want(Wanted::Link {
        kind: Kind::Arrow,
        from: from.to_owned(),
        to: to.to_owned(),
        label: String::new(),
        name: None,
        colour: Colour::Plain,
        via: vec![cell.to_owned()],
    })
}

#[test]
fn two_arrows_sent_the_same_way_out_of_one_thing_are_not_left_along_each_other() {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    let drawn = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[
            at("Server", "C3"),
            at("Database", "B7"),
            at("Cache", "D7"),
            through("Server", "Database", "C5"),
            through("Server", "Cache", "C5"),
        ],
        &[],
    );
    let faults: Vec<String> = own(&scene.things())
        .into_iter()
        .filter(|f| f.rule == "along")
        .map(|f| f.what)
        .collect();
    // Either the app found them ways of their own, or the call was refused for it.
    assert!(
        faults.is_empty() && (drawn.is_ok() || scene.things().is_empty()),
        "{drawn:?} {faults:?}"
    );
    if let Err(refused) = drawn {
        assert!(refused.why.contains("along"), "{}", refused.why);
    }
}
