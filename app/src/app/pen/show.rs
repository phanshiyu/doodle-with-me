//! Showing the parts of a planned diagram, one at a time, and bringing what is on the board up to
//! a changed plan.

use crate::app::layout::{Diagram, Piece, Status, is_area};
use crate::domain::page::{Kind, Mark};
use crate::scene::{Item, Rect, Thing, path_of, pixel};

use super::{MOST_SHOWN, Plan, along, lettered, stands, way_between};

/// Whether two things lie on each other, one not being inside the other.
fn on(a: Rect, b: Rect) -> bool {
    a.grown(-3.0).shared(b.grown(-3.0)) > 0.0 && !a.contains(b) && !b.contains(a)
}

impl<N: FnMut() -> String> Plan<'_, N> {
    fn diagram_of(&mut self, target: &str, diagram: Option<&str>) -> Option<(usize, String)> {
        let only = match diagram {
            Some(name) => {
                let found = self.book.get(name);
                if found.is_none() {
                    self.refuse(target, &format!("there is no diagram called \"{name}\""));
                    return None;
                }
                found
            }
            None => None,
        };
        let found = match lettered(self.scene, self.book, target) {
            Some(thing) => self.book.shown_by(&thing.id),
            None => self.book.find(target, only, self.scene),
        }
        .and_then(|at| {
            let piece = self.book.diagrams.get(at.diagram)?.pieces.get(at.piece)?;
            Some((at.diagram, piece.key.clone()))
        });
        if let Some((diagram, _)) = &found {
            self.book.focus_on(*diagram);
        }
        found
    }

    fn status(&self, diagram: usize, key: &str) -> Status {
        self.book
            .diagrams
            .get(diagram)
            .map_or(Status::Hidden, |d| d.status(key, self.scene))
    }

    fn piece(&self, diagram: usize, key: &str) -> Option<Piece> {
        self.book.diagrams.get(diagram)?.piece(key).cloned()
    }

    fn waits(&self, diagram: usize, key: &str) -> bool {
        self.book
            .diagrams
            .get(diagram)
            .is_some_and(|d| d.waits(key, self.scene, &[]))
    }

    /// Draws or stretches the areas round a part that is about to be drawn, the outermost first.
    fn fit_areas(&mut self, diagram: usize, part: &Piece) {
        let mut areas = Vec::new();
        let mut holder = part.holder.clone();
        while let Some(key) = holder.take() {
            if areas.contains(&key) || !is_area(&key) {
                break;
            }
            holder = self.piece(diagram, &key).and_then(|p| p.holder);
            areas.push(key);
        }
        for key in areas.iter().rev() {
            let Some(area) = self
                .book
                .diagrams
                .get(diagram)
                .and_then(|d| d.target(key, self.scene, &[&part.key]))
            else {
                continue;
            };
            match self.status(diagram, key) {
                Status::Hidden => self.put(diagram, &area, area.mark.clone(), Vec::new()),
                Status::Shown | Status::Stale => self.stretch(diagram, &area),
                Status::Theirs | Status::Removed => {}
            }
        }
    }

    /// Draws an area's edge again where it has to be larger.
    fn stretch(&mut self, diagram: usize, area: &Piece) {
        let Some(shape) = self
            .book
            .diagrams
            .get(diagram)
            .and_then(|d| d.shape(&area.key))
            .map(str::to_owned)
        else {
            return;
        };
        let Some(old) = self.scene.item(&shape).map(|i| i.mark.clone()) else {
            return;
        };
        let mut new = area.mark.clone();
        new.name(&shape);
        if Rect::of(&new) == Rect::of(&old) && new.label == old.label {
            return;
        }
        let id = (self.next)();
        self.made.push(id.clone());
        self.scene.change(id, self.sentence, new, Vec::new());
    }

    /// The thing on the board that shows a piece.
    fn on_board(&self, diagram: usize, key: &str) -> Option<Thing> {
        let shape = self.book.diagrams.get(diagram)?.shape(key)?;
        self.scene.things().into_iter().find(|t| t.id == shape)
    }

    pub(super) fn show(&mut self, target: &str, diagram: Option<&str>) {
        let Some((diagram, key)) = self.diagram_of(target, diagram) else {
            if diagram.is_none() {
                let why = format!(
                    "no plan has a part called \"{target}\"; plan it first, or look for the names"
                );
                self.refuse(&format!("show {target}"), &why);
            }
            return;
        };
        match self.status(diagram, &key) {
            // A part the agent has spoken about, and that was cut off, may come back unspoken.
            Status::Hidden
                if self.silent
                    && !self
                        .book
                        .diagrams
                        .get(diagram)
                        .is_some_and(|d| d.has_spoken_of(&key)) =>
            {
                self.refuse(
                    &format!("show {target}"),
                    "new things are drawn while you explain them, so say a sentence with it",
                );
            }
            Status::Hidden if self.waits(diagram, &key) => self.notes.push(format!(
                "\"{target}\" is drawn round its parts as they appear"
            )),
            Status::Hidden => {
                if !self.silent
                    && let Some(d) = self.book.diagrams.get_mut(diagram)
                {
                    d.speaks_of(&key);
                }
                self.reveal(diagram, &key, target);
            }
            Status::Stale => self.update(diagram, &key),
            Status::Shown => self
                .notes
                .push(format!("\"{target}\" is on the board already")),
            Status::Theirs => self.notes.push(format!(
                "\"{target}\" is theirs now, so it stays as they have it"
            )),
            Status::Removed => self.notes.push(format!(
                "they took \"{target}\" off the board; ask them before drawing it again"
            )),
        }
    }

    /// Moves a part to where its plan has it now.
    pub(super) fn settle(&mut self, target: &str, diagram: Option<&str>) {
        let what = format!("move {target}");
        let Some((diagram, key)) = self.diagram_of(target, diagram) else {
            self.refuse(
                &what,
                "move needs a place, such as below, for anything not planned",
            );
            return;
        };
        match self.status(diagram, &key) {
            Status::Stale
                if self
                    .book
                    .diagrams
                    .get(diagram)
                    .is_some_and(Diagram::in_order) =>
            {
                self.tidy_up(diagram);
            }
            Status::Stale => self.update(diagram, &key),
            Status::Theirs => self.refuse(&what, "it is theirs now, so ask them to move it"),
            _ => self.refuse(&what, "it is where the plan has it"),
        }
    }

    /// After a change that laid a diagram out afresh, everything it moved goes there at once, in
    /// one glide of the pen.
    fn tidy_up(&mut self, diagram: usize) {
        let Some(found) = self.book.diagrams.get(diagram) else {
            return;
        };
        if !found.in_order() {
            return;
        }
        // An area goes round where its parts are going, not where they are.
        let going: Vec<&str> = found
            .pieces
            .iter()
            .filter(|p| !is_area(&p.key))
            .filter(|p| found.status(&p.key, self.scene) == Status::Stale)
            .map(|p| p.key.as_str())
            .collect();
        let stale: Vec<(Piece, String)> = found
            .pieces
            .iter()
            .filter(|p| {
                let area = is_area(&p.key) && !found.waits(&p.key, self.scene, &[]);
                area || found.status(&p.key, self.scene) == Status::Stale
            })
            .filter_map(|p| {
                let target = found.target(&p.key, self.scene, &going)?;
                Some((target, found.shape(&p.key)?.to_owned()))
            })
            .collect();
        let tied: Vec<(Piece, String)> = found
            .pieces
            .iter()
            .filter(|p| p.tied)
            .filter_map(|p| Some((p.clone(), found.shape(&p.key)?.to_owned())))
            .collect();
        let mut marks: Vec<Mark> = Vec::new();
        for (piece, shape) in stale.iter().filter(|(p, _)| !p.tied) {
            let Some(old) = self.scene.item(shape).map(|i| i.mark.clone()) else {
                continue;
            };
            if self.onto_theirs(piece, Rect::of(&old)) {
                continue;
            }
            let mut new = piece.mark.clone();
            new.name(shape);
            new.from.clone_from(&old.from);
            new.to.clone_from(&old.to);
            if is_area(&piece.key) && Rect::of(&new) == Rect::of(&old) {
                continue;
            }
            marks.push(new);
        }
        if marks.is_empty() && stale.is_empty() {
            return;
        }
        let mut arrows = self.arrows_after(diagram, &tied, &marks);
        // Arrows the plan no longer has, and rings, follow what they were tied to.
        let following: Vec<Mark> = self
            .rerouted(&marks)
            .into_iter()
            .filter(|mark| {
                !marks
                    .iter()
                    .chain(&arrows)
                    .any(|done| done.shape == mark.shape)
            })
            .collect();
        arrows.extend(following);
        marks.append(&mut arrows);
        if marks.is_empty() {
            return;
        }
        let first = marks.remove(0);
        let id = (self.next)();
        self.made.push(id.clone());
        self.scene.change(id, self.sentence, first, marks);
    }

    /// The arrows as they have to go once everything in `marks` is where it goes.
    fn arrows_after(&self, diagram: usize, tied: &[(Piece, String)], marks: &[Mark]) -> Vec<Mark> {
        // Where each thing will be, to tell whether an arrow's planned way still fits.
        let things = self.scene.things();
        let after = |id: &str| {
            marks
                .iter()
                .find(|m| m.shape == id)
                .map(Rect::of)
                .or_else(|| things.iter().find(|t| t.id == id).map(|t| t.rect))
        };
        let mut arrows = Vec::new();
        for (piece, shape) in tied {
            let Some(old) = self.scene.item(shape).map(|i| i.mark.clone()) else {
                continue;
            };
            let (Some(from), Some(to), Some([a, b])) = (&old.from, &old.to, &piece.ends) else {
                continue;
            };
            let planned = |key: &str| {
                self.book
                    .diagrams
                    .get(diagram)
                    .and_then(|d| d.piece(key))
                    .map(Piece::rect)
            };
            let new = if stands(after(from), planned(a)) && stands(after(to), planned(b)) {
                let mut new = piece.mark.clone();
                new.name(shape);
                new.from.clone_from(&old.from);
                new.to.clone_from(&old.to);
                new
            } else {
                let (Some(a), Some(b)) = (
                    things.iter().find(|t| t.id == *from),
                    things.iter().find(|t| t.id == *to),
                ) else {
                    continue;
                };
                let (mut a, mut b) = (a.clone(), b.clone());
                a.rect = after(from).unwrap_or(a.rect);
                b.rect = after(to).unwrap_or(b.rect);
                along(old.clone(), &way_between(&things, &a, &b, &old))
            };
            if new != old {
                arrows.push(new);
            }
        }
        arrows
    }

    /// Whether moving a part to its place would put it on something the person drew.
    fn onto_theirs(&mut self, piece: &Piece, was: Rect) -> bool {
        let onto =
            self.scene.things().iter().any(|t| {
                !t.mine && !t.kind.joins() && on(piece.rect(), t.rect) && !on(was, t.rect)
            });
        if onto {
            self.notes.push(format!(
                "\"{}\" stays where it is: the plan would put it on something of theirs",
                piece.name
            ));
        }
        onto
    }

    /// What has to be shown before a part, the part itself last.
    fn needed(&self, diagram: usize, key: &str, found: &mut Vec<String>, deep: usize) {
        if deep > 8 || found.iter().any(|k| k == key) {
            return;
        }
        let Some(piece) = self.piece(diagram, key) else {
            return;
        };
        for need in &piece.needs {
            if self.status(diagram, need) == Status::Hidden {
                self.needed(diagram, need, found, deep.saturating_add(1));
            }
        }
        found.push(key.to_owned());
    }

    fn reveal(&mut self, diagram: usize, key: &str, target: &str) {
        let mut wanted = Vec::new();
        self.needed(diagram, key, &mut wanted, 0);
        let room = MOST_SHOWN.saturating_sub(self.drawn);
        // An area's edge comes with its parts, and takes none of the sentence's room.
        let counted = |plan: &Self, key: &str| {
            plan.piece(diagram, key)
                .is_some_and(|p| !p.framing && !is_area(&p.key))
        };
        let all = wanted.iter().filter(|k| counted(self, k)).count();
        if all > room {
            self.notes.push(format!(
                "\"{target}\" waits: with what has to come first it is {all} things, and this \
                 sentence has room for {room}; show it again in your next one"
            ));
        }
        for key in wanted {
            let counts = counted(self, &key);
            if counts && self.drawn >= MOST_SHOWN {
                break;
            }
            self.draw_piece(diagram, &key);
            if counts {
                self.drawn = self.drawn.saturating_add(1);
            }
        }
    }

    /// The frame of a diagram that has to be there for a part: its title, what holds it, and what
    /// it brings along.
    fn frames(&self, diagram: usize, piece: &Piece) -> Vec<String> {
        let mut found = vec![crate::app::layout::TITLE_KEY.to_owned()];
        let mut holder = piece.holder.clone();
        while let Some(key) = holder.take() {
            let Some(above) = self.piece(diagram, &key) else {
                break;
            };
            holder.clone_from(&above.holder);
            if found.contains(&key) {
                break;
            }
            if above.framing {
                found.insert(1, key);
            }
        }
        found.extend(piece.brings.iter().cloned());
        found.retain(|key| {
            *key != piece.key
                && self.piece(diagram, key).is_some()
                && self.status(diagram, key) == Status::Hidden
        });
        found
    }

    /// Changes what has to change before a part can be drawn: what holds it, and what would lie
    /// under it. In a diagram that reads in order, everything that has shifted goes along.
    fn make_room(&mut self, diagram: usize, piece: &Piece) {
        // A diagram laid out afresh, or one that reads in order, moves all it has to at once.
        if self
            .book
            .diagrams
            .get(diagram)
            .is_some_and(Diagram::in_order)
        {
            self.tidy_up(diagram);
            return;
        }
        let Some(found) = self.book.diagrams.get(diagram) else {
            return;
        };
        let ordered = false;
        let mut holders = Vec::new();
        let mut holder = piece.holder.clone();
        while let Some(key) = holder {
            if holders.contains(&key) {
                break;
            }
            holder = found.piece(&key).and_then(|p| p.holder.clone());
            holders.push(key);
        }
        let stale: Vec<String> = found
            .pieces
            .iter()
            .filter(|p| p.ends.is_none() || ordered)
            .filter(|p| found.status(&p.key, self.scene) == Status::Stale)
            .filter(|p| {
                ordered
                    || holders.contains(&p.key)
                    || found
                        .place(&p.key, self.scene)
                        .is_some_and(|at| on(at, piece.rect()))
            })
            .map(|p| p.key.clone())
            .collect();
        for key in stale {
            self.update(diagram, &key);
        }
    }

    /// Puts a part clear of what the person has drawn since it was planned.
    fn clear_of_theirs(&mut self, diagram: usize, piece: &mut Piece) {
        if piece.ends.is_some() || piece.framing {
            return;
        }
        let theirs: Vec<Rect> = self
            .scene
            .things()
            .into_iter()
            .filter(|t| !t.mine && !t.kind.joins())
            .map(|t| t.rect)
            .collect();
        let at = piece.rect();
        if !theirs.iter().any(|t| on(at, *t) || at.contains(*t)) {
            return;
        }
        let mut taken = theirs;
        if let Some(found) = self.book.diagrams.get(diagram) {
            taken.extend(
                found
                    .pieces
                    .iter()
                    .filter(|p| p.key != piece.key && p.ends.is_none() && !p.framing)
                    .map(Piece::extent),
            );
        }
        let free = |spot: Rect| !taken.iter().any(|t| spot.touches(*t, 20.0));
        let spot = (1..40_i32)
            .flat_map(|n| {
                let far = f64::from(n) * 40.0;
                [(far, 0.0), (0.0, far), (-far, 0.0), (0.0, -far)]
            })
            .map(|(x, y)| Rect::new(at.x + x, at.y + y, at.width, at.height))
            .find(|spot| free(*spot));
        if let Some(spot) = spot {
            piece.mark = piece
                .mark
                .shifted(pixel(spot.x - at.x), pixel(spot.y - at.y));
            self.notes.push(format!(
                "they drew where \"{}\" was going, so it went beside",
                piece.name
            ));
            self.book.replace(diagram, piece);
        }
    }

    /// The path of an arrow between where its ends really are, if that is not where the plan had
    /// them.
    fn joined(&self, diagram: usize, piece: &Piece, ends: &[Thing; 2]) -> Mark {
        let planned = |n: usize| {
            piece
                .ends
                .as_ref()
                .and_then(|e| e.get(n))
                .and_then(|key| self.book.diagrams.get(diagram)?.piece(key))
                .map(Piece::rect)
        };
        let [a, b] = ends;
        if stands(Some(a.rect), planned(0)) && stands(Some(b.rect), planned(1)) {
            return piece.mark.clone();
        }
        let things = self.scene.things();
        along(piece.mark.clone(), &way_between(&things, a, b, &piece.mark))
    }

    fn draw_piece(&mut self, diagram: usize, key: &str) {
        let Some(mut piece) = self.piece(diagram, key) else {
            return;
        };
        for frame in self.frames(diagram, &piece) {
            self.draw_piece(diagram, &frame);
        }
        if self.status(diagram, key) != Status::Hidden || self.waits(diagram, key) {
            return;
        }
        self.make_room(diagram, &piece);
        self.fit_areas(diagram, &piece);
        self.clear_of_theirs(diagram, &mut piece);
        let ends = piece
            .ends
            .as_ref()
            .map(|[from, to]| (self.on_board(diagram, from), self.on_board(diagram, to)));
        let mut around = Vec::new();
        let mut mark = piece.mark.clone();
        match ends {
            Some((Some(a), Some(b))) if piece.tied => {
                let ids = (a.id.clone(), b.id.clone());
                mark = self.joined(diagram, &piece, &[a, b]);
                mark.from = Some(ids.0);
                mark.to = Some(ids.1);
            }
            Some((Some(a), Some(b))) => around = vec![a.id, b.id],
            Some(_) => {
                self.missed(&piece.name, "one of its ends is not on the board");
                return;
            }
            None => {}
        }
        self.put(diagram, &piece, mark, around);
        let shape = self.book.diagrams.get(diagram).and_then(|d| d.shape(key));
        if let Some(shape) = shape.map(str::to_owned)
            && piece.ends.is_none()
            && !piece.framing
        {
            self.go_round(diagram, &shape);
        }
    }

    /// Puts a piece on the board as a new shape.
    fn put(&mut self, diagram: usize, piece: &Piece, mut mark: Mark, around: Vec<String>) {
        if self.scene.full() {
            self.missed(&piece.name, "the board is full; erase something first");
            return;
        }
        let shape = (self.next)();
        mark.name(&shape);
        let Some(found) = self.book.diagrams.get_mut(diagram) else {
            return;
        };
        let holder = piece
            .holder
            .as_ref()
            .and_then(|key| found.shape(key))
            .map(str::to_owned);
        let group = found.name.clone();
        found.show(&piece.key, &shape);
        self.made.push(shape.clone());
        self.scene.draw(Item {
            mark,
            name: piece.name.clone(),
            sentence: self.sentence,
            around,
            diagram: Some(group),
        });
        self.scene.put_inside(&shape, holder.as_deref());
    }

    /// Arrows that are on the board and now run through a part that has just been drawn take
    /// another way.
    fn go_round(&mut self, diagram: usize, shape: &str) {
        let Some(new) = self.scene.things().into_iter().find(|t| t.id == shape) else {
            return;
        };
        let Some(found) = self.book.diagrams.get(diagram) else {
            return;
        };
        let shown: Vec<(String, String)> = found
            .pieces
            .iter()
            .filter(|p| p.tied)
            .filter_map(|p| Some((p.key.clone(), found.shape(&p.key)?.to_owned())))
            .collect();
        // All of them at once, as one stroke of the pen.
        let mut others = Vec::new();
        for (key, arrow) in shown {
            let things = self.scene.things();
            let Some(line) = things.iter().find(|t| t.id == arrow) else {
                continue;
            };
            let [Some(from), Some(to)] = &line.ends else {
                continue;
            };
            let (from, to) = (from.clone(), to.clone());
            let crossed =
                from != new.id && to != new.id && new.rect.grown(-4.0).crossed(&line.path);
            if !crossed {
                continue;
            }
            let (Some(a), Some(b), Some(old), Some(piece)) = (
                things.iter().find(|t| t.id == from),
                things.iter().find(|t| t.id == to),
                self.scene.item(&arrow).map(|i| i.mark.clone()),
                self.piece(diagram, &key),
            ) else {
                continue;
            };
            // The plan's own way goes round every part it has.
            let mark = self
                .planned_arrow(diagram, &arrow, &old)
                .filter(|m| !new.rect.grown(-4.0).crossed(&path_of(m)))
                .unwrap_or_else(|| {
                    let way = way_between(&things, a, b, &old);
                    let mut mark = along(old, &way);
                    mark.label.clone_from(&piece.mark.label);
                    mark
                });
            others.push(mark);
        }
        if others.is_empty() {
            return;
        }
        let first = others.remove(0);
        let id = (self.next)();
        self.made.push(id.clone());
        self.scene.change(id, self.sentence, first, others);
    }

    /// Brings every arrow on the board that is out of date up to its plan, in one stroke: its
    /// plan's way where its ends stand as planned, else the way it has, and what it says.
    fn retie(&mut self, diagram: usize) {
        let Some(found) = self.book.diagrams.get(diagram) else {
            return;
        };
        let mut marks: Vec<Mark> = found
            .pieces
            .iter()
            .filter(|p| p.tied && found.status(&p.key, self.scene) == Status::Stale)
            .filter_map(|p| {
                let shape = found.shape(&p.key)?;
                let old = self.scene.item(shape)?.mark.clone();
                let new = self.planned_arrow(diagram, shape, &old).unwrap_or_else(|| {
                    let mut new = p.mark.clone();
                    new.name(shape);
                    new.from.clone_from(&old.from);
                    new.to.clone_from(&old.to);
                    (new.x, new.y) = (old.x, old.y);
                    (new.width, new.height) = (old.width, old.height);
                    new.points.clone_from(&old.points);
                    new
                });
                (new != old).then_some(new)
            })
            .collect();
        if marks.is_empty() {
            return;
        }
        let first = marks.remove(0);
        let id = (self.next)();
        self.made.push(id.clone());
        self.scene.change(id, self.sentence, first, marks);
    }

    /// Glides a part that is on the board to what its plan now says, with the arrows on it.
    fn update(&mut self, diagram: usize, key: &str) {
        if self.piece(diagram, key).is_some_and(|p| p.tied) {
            self.retie(diagram);
            return;
        }
        let (Some(piece), Some(shape)) = (
            self.book
                .diagrams
                .get(diagram)
                .and_then(|d| d.target(key, self.scene, &[])),
            self.book
                .diagrams
                .get(diagram)
                .and_then(|d| d.shape(key))
                .map(str::to_owned),
        ) else {
            return;
        };
        let Some(old) = self.scene.item(&shape).map(|i| i.mark.clone()) else {
            return;
        };
        let was = Rect::of(&old);
        if self.onto_theirs(&piece, was) {
            return;
        }
        let mut new = piece.mark.clone();
        new.name(&shape);
        new.from.clone_from(&old.from);
        new.to.clone_from(&old.to);
        let mut also = Vec::new();
        if !old.kind.joins() && old.kind != Kind::Ring {
            let moved = [new.clone()];
            also = self.rerouted(&moved);
            // The plan's own way is kept for the arrows whose ends are both where it has them.
            for arrow in &mut also {
                let planned = self.planned_arrow(diagram, &arrow.shape, &new);
                if let Some(planned) = planned {
                    *arrow = planned;
                }
            }
        }
        let id = (self.next)();
        self.made.push(id.clone());
        let moved = was != Rect::of(&new);
        self.scene.change(id, self.sentence, new, also);
        if moved {
            self.go_round(diagram, &shape);
        }
    }

    fn planned_arrow(&self, diagram: usize, shape: &str, moved: &Mark) -> Option<Mark> {
        let found = self.book.diagrams.get(diagram)?;
        let drawn = self.scene.item(shape)?.mark.clone();
        let piece = found
            .pieces
            .iter()
            .find(|p| found.shape(&p.key) == Some(shape))?;
        let at = |key: &String| {
            let own = found.shape(key)?;
            let rect = if own == moved.shape {
                Rect::of(moved)
            } else {
                Rect::of(&self.scene.item(own)?.mark)
            };
            Some(stands(Some(rect), Some(found.piece(key)?.rect())))
        };
        let [from, to] = piece.ends.as_ref()?;
        if !(at(from)? && at(to)?) {
            return None;
        }
        let mut mark = piece.mark.clone();
        mark.name(shape);
        mark.from = drawn.from;
        mark.to = drawn.to;
        Some(mark)
    }
}
