//! Arrows that leave one thing for two others, or reach one thing from two, may share a short
//! stub and then part. A long shared stretch is one arrow drawn twice.

use super::*;

/// A server, and two things below it, each joined by an arrow that leaves the server downwards
/// for `stub` pixels and then goes sideways and down: the two share that first stretch.
fn forked(stub: i32, into: [&str; 2]) -> Scene {
    laid(stub, into, false)
}

/// The same, with the arrows running the other way: two things into one.
fn joined(stub: i32) -> Scene {
    laid(stub, ["Database", "Cache"], true)
}

fn laid(stub: i32, into: [&str; 2], reversed: bool) -> Scene {
    let mut scene = Scene::default();
    let server = mark("s1", Kind::Box, 860, 200, 180, 90, "Server");
    let left = mark("s2", Kind::Box, 560, 640, 180, 90, into[0]);
    let right = mark("s3", Kind::Box, 1160, 640, 180, 90, into[1]);
    for made in [&server, &left, &right] {
        add(&mut scene, made.clone(), 1);
    }
    for (shape, to, across) in [("s4", &left, -300), ("s5", &right, 300)] {
        let mut made = mark(shape, Kind::Arrow, 950, 296, 0, 0, "");
        made.points = vec![[0, 0], [0, stub], [across, stub], [across, 340]];
        let (a, b) = (server.shape.clone(), to.shape.clone());
        (made.from, made.to) = if reversed {
            (Some(b), Some(a))
        } else {
            (Some(a), Some(b))
        };
        add(&mut scene, made, 1);
    }
    fake_page::draw(&mut scene);
    scene
}

fn alongs(scene: &Scene) -> Vec<String> {
    own(&scene.things())
        .into_iter()
        .filter(|f| f.rule == "along")
        .map(|f| f.what)
        .collect()
}

#[test]
fn two_arrows_from_one_thing_may_share_a_short_stub_and_then_part() {
    let scene = forked(40, ["Database", "Cache"]);
    assert_eq!(alongs(&scene), Vec::<String>::new());
}

#[test]
fn a_long_shared_stretch_is_one_arrow_drawn_twice() {
    for stub in [60, 124] {
        let scene = forked(stub, ["Database", "Cache"]);
        assert_eq!(alongs(&scene).len(), 1, "{stub} px: {:?}", alongs(&scene));
    }
}

#[test]
fn a_fault_that_got_longer_is_a_new_one() {
    let short = own(&forked(60, ["Database", "Cache"]).things());
    let long = own(&forked(124, ["Database", "Cache"]).things());
    let (short, long) = (
        short.iter().find(|f| f.rule == "along"),
        long.iter().find(|f| f.rule == "along"),
    );
    let (Some(short), Some(long)) = (short, long) else {
        assert!(short.is_some() && long.is_some(), "no fault to compare");
        return;
    };
    assert_eq!(short.key(), long.key());
    // The same pair at fault again, no worse, is the old fault; at more than before it is not.
    assert!(!short.is_new_in(std::slice::from_ref(short)));
    assert!(long.is_new_in(std::slice::from_ref(short)));
    assert!(!short.is_new_in(std::slice::from_ref(long)));
}

#[test]
fn the_same_goes_for_two_arrows_into_one_thing() {
    assert_eq!(alongs(&joined(40)), Vec::<String>::new());
    assert_eq!(alongs(&joined(124)).len(), 1, "{:?}", alongs(&joined(124)));
}
