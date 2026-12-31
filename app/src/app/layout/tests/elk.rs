//! What has to hold of a diagram that ELK set out.

use super::*;
use crate::domain::arrange::Answer;

const SHOP: &str = "flowchart LR
  subgraph front [Front door]
    gate[Gateway]
    login[Login]
  end
  subgraph shop [Shop]
    cart[Cart]
    pay[Payments]
    jobs[[Jobs]]
  end
  gate -->|who is it| login
  gate -->|adds| cart
  gate -->|pays| pay
  cart -->|asks| pay
  cart -->|cart| cart
  pay -->|receipt| jobs
  mail[Mailer] -->|takes| jobs
  front --> shop
";

fn planned(text: &str, change: impl FnOnce(&mut Answer)) -> Book {
    let mut set_out = question(text).and_then(elk_now);
    assert!(set_out.is_some());
    if let Some(answer) = &mut set_out {
        change(answer);
    }
    let mut book = Book::default();
    let stock = book.take_in(&Scene::default(), &planning("d", text), set_out);
    assert!(stock.is_ok(), "{stock:?}");
    book
}

/// Everything shown, as the board would have it.
fn shown(book: &mut Book) -> Scene {
    let mut scene = Scene::default();
    let Some(diagram) = book.diagrams.first_mut() else {
        return scene;
    };
    for (n, piece) in diagram.pieces.iter().enumerate() {
        let shape = format!("s{n}");
        let mut mark = piece.mark.clone();
        mark.name(&shape);
        diagram.shown.insert(piece.key.clone(), shape);
        scene.draw(Item {
            mark,
            name: piece.name.clone(),
            sentence: 0,
            around: Vec::new(),
            diagram: Some("d".to_owned()),
        });
    }
    scene
}

#[test]
fn keeps_every_promise_and_every_arrow() {
    let book = planned(SHOP, |_| ());
    let found = book.diagrams.first().map(Diagram::broken);
    assert_eq!(found, Some(Vec::new()));
    let arrows = pieces(&book).iter().filter(|p| p.ends.is_some()).count();
    assert_eq!(arrows, 8);
}

/// The arrow points at the queue, and the work goes the other way: the mailer comes after it.
#[test]
fn a_consumer_comes_after_its_queue() {
    let answer = question(SHOP).and_then(elk_now);
    let left = |n: usize| answer.as_ref()?.parts.get(n).map(|r| r[0]);
    assert!(left(4) < left(5), "{:?} {:?}", left(4), left(5));
}

/// An answer for another diagram, or one that makes no sense, is left alone.
#[test]
fn an_answer_that_does_not_fit_is_not_used() {
    let ours = {
        let mut book = Book::default();
        assert!(book.plan(&Scene::default(), &planning("d", SHOP)).is_ok());
        pieces(&book).to_vec()
    };
    let bad: [fn(&mut Answer); 4] = [
        |a| a.parts.truncate(1),
        |a| a.ways.truncate(1),
        |a| a.parts.iter_mut().for_each(|r| r[0] = f64::NAN),
        |a| a.ways.iter_mut().for_each(Vec::clear),
    ];
    for change in bad {
        assert_eq!(pieces(&planned(SHOP, change)), ours);
    }
}

/// One part more leaves everything else where it is: the parts, and the arrows between them. The
/// title stays above it all.
#[test]
fn one_part_more_moves_nothing() {
    let mut book = planned(SHOP, |_| ());
    let scene = shown(&mut book);
    let before = pieces(&book).to_vec();
    let more = format!("{SHOP}  pay -->|asks| bank[Bank]\n");
    let set_out = question(&more).and_then(elk_now);
    let stock = book.take_in(&scene, &planning("d", &more), set_out);
    assert!(stock.as_ref().is_ok_and(|s| !s.relaid), "{stock:?}");
    for was in before.iter().filter(|p| !is_area(&p.key) && !p.framing) {
        let now = pieces(&book).iter().find(|p| p.key == was.key);
        let to_an_area = was.ends.iter().flatten().any(|end| is_area(end));
        assert!(
            to_an_area || now.is_some_and(|now| now.mark == was.mark),
            "{} moved: {:?} to {:?}",
            was.name,
            was.mark,
            now.map(|p| &p.mark)
        );
    }
}

#[test]
fn a_dot_stays_a_dot() {
    let text = "stateDiagram-v2
  [*] --> Placed
  Placed --> Paid
  Placed --> Lost
  Paid --> [*]
  Lost --> [*]
  Placed --> [*]
";
    let book = planned(text, |_| ());
    let dots: Vec<(i32, i32)> = pieces(&book)
        .iter()
        .filter(|p| ["start", "end"].contains(&p.name.as_str()))
        .map(|p| (p.mark.width, p.mark.height))
        .collect();
    assert_eq!(dots.len(), 2);
    assert!(dots.iter().all(|(w, h)| w == h), "{dots:?}");
}
