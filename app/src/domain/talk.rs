//! What passes between the agent's tools and the call.

use super::page::{Colour, Kind};

/// Which side of something a new thing goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    RightOf,
    LeftOf,
    Above,
    Below,
    Inside,
    /// In the same room as another path, so that several make one picture.
    Over,
    /// On the board's grid: `of` is a cell or a block of them.
    At,
}

/// Where a thing goes, said by the name of another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) side: Side,
    pub(crate) of: String,
}

/// One thing the agent asks the pen to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Wanted {
    /// A box, circle, diamond or text. For a text, `label` is the text.
    Thing {
        kind: Kind,
        label: String,
        name: Option<String>,
        colour: Colour,
        place: Option<Place>,
        /// How many of it, when it stands for several.
        count: Option<String>,
    },
    /// An arrow or a line between two things.
    Link {
        kind: Kind,
        from: String,
        to: String,
        label: String,
        name: Option<String>,
        colour: Colour,
        /// Cells the line goes through.
        via: Vec<String>,
    },
    /// A ring around things, to point them out.
    Ring {
        around: Vec<String>,
        name: Option<String>,
        colour: Colour,
    },
    /// A freehand stroke. The points are in a square 1000 wide, scaled to `size` pixels.
    Path {
        points: Vec<[u16; 2]>,
        size: u16,
        name: Option<String>,
        colour: Colour,
        place: Option<Place>,
    },
    /// With no place, a diagram's part goes where its plan now has it.
    Move {
        target: String,
        place: Option<Place>,
        diagram: Option<String>,
    },
    Erase {
        target: String,
    },
    /// A heading with its lines under it.
    List {
        heading: String,
        lines: Vec<String>,
        name: Option<String>,
        colour: Colour,
        place: Option<Place>,
    },
    /// Changes one line of a list.
    Line {
        target: String,
        edit: Edit,
    },
    /// Puts other words on a shape or a text.
    Reword {
        target: String,
        to: String,
    },
    /// Lines these up, evens their sizes and spaces them.
    Tidy {
        targets: Vec<String>,
    },
    /// Gives a thing another colour.
    Recolour {
        target: String,
        colour: Colour,
    },
    /// Changes how many a thing stands for.
    Count {
        target: String,
        count: String,
    },
    /// A part of a diagram, by its name.
    Show {
        target: String,
        diagram: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Want {
    pub(crate) wanted: Wanted,
    /// The person asked for this in so many words, so it may be done to what is theirs.
    pub(crate) they_asked: bool,
    pub(crate) on_word: Option<String>,
}

/// Why two things may lie on each other: the agent's own words, sent with the drawing or plan
/// that does it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reason {
    /// Both things, by name.
    pub(crate) things: [String; 2],
    pub(crate) why: String,
}

/// A diagram the agent hands over, in the plan language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Planning {
    pub(crate) name: String,
    pub(crate) text: String,
    pub(crate) title: Option<String>,
    /// Which diagram or thing it goes below or right of.
    pub(crate) place: Option<Place>,
    /// Reasons for things that have to lie on each other.
    pub(crate) reasons: Vec<Reason>,
    /// Why this is another diagram, when one of the agent's is on the board already.
    pub(crate) new_diagram_because: Option<String>,
}

/// What the app says of a plan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Stock {
    pub(crate) name: String,
    /// The names in the order they would best be shown.
    pub(crate) order: Vec<String>,
    pub(crate) problems: Vec<String>,
    /// Against the plan it replaces: what is new, drawn differently, moved, and gone.
    pub(crate) new: Vec<String>,
    pub(crate) changed: Vec<String>,
    pub(crate) moved: Vec<String>,
    pub(crate) gone: Vec<String>,
    /// The cell of each part.
    pub(crate) cells: Vec<(String, String)>,
    /// The diagram was laid out afresh, and the pen moves what is on the board.
    pub(crate) relaid: bool,
    /// The promises the layout could not keep, by rule, and how often.
    pub(crate) broke: Vec<(&'static str, usize)>,
}

/// What a waiting `say`, `listen` or hook is told about the person.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Told {
    pub(crate) said: Option<String>,
    /// `said` is only a few words speech wasn't sure of.
    pub(crate) unsure: bool,
    /// Each finished remark by itself, in order, when `said` joins more than one.
    pub(crate) each: Vec<String>,
    /// The part of the agent's last sentences that was really played.
    pub(crate) heard_of_you: String,
    /// Words that already went out with another call and have had no answer. Not new ones.
    pub(crate) answer_first: Option<String>,
    /// Sentences that were accepted and then thrown away by what the person said, never heard.
    /// Each is cut short.
    pub(crate) not_said: Vec<String>,
    /// Their answer to a question was a short sound that no words could be made out of.
    pub(crate) unclear: bool,
}

/// A picture of part of the board, or all of it, as a PNG in base64.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picture {
    /// Where it is and what is in it.
    pub(crate) line: String,
    pub(crate) png: String,
}

/// What the person did on the board since the agent was last told. It travels with what they said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct News {
    /// In words. Anything quoted in it was written on the board.
    pub(crate) on_board: Vec<String>,
    /// When words can't describe what they did.
    pub(crate) pictures: Vec<Picture>,
    pub(crate) note: Option<String>,
    /// The whole board as text, when the agent may no longer remember it.
    pub(crate) board: Option<String>,
    /// What a stop took back before it was drawn.
    pub(crate) not_drawn: Vec<String>,
    /// What was held up by their talking and is being drawn anyway, so that it isn't asked for
    /// again.
    pub(crate) still_drawing: Vec<String>,
    /// Three or more things they put on each other, and then were quiet.
    pub(crate) they_rearranged: Vec<String>,
}

/// What happens to a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Edit {
    Add(String),
    Strike(String),
    Reword { from: String, to: String },
}

/// A line of a list as it is written in its box: a struck one begins with `~`.
pub(crate) const STRUCK: char = '~';
/// What every line of a list begins with.
pub(crate) const BULLET: &str = "• ";

/// A count of things as it may be written on one: a number up to four digits, or `N`.
pub(crate) fn many(text: &str) -> Option<String> {
    let text = text.trim().trim_start_matches(['x', '×']);
    let number = (1..=4).contains(&text.len()) && text.chars().all(|c| c.is_ascii_digit());
    (number && text != "0" && text != "1" || text.eq_ignore_ascii_case("n"))
        .then(|| text.to_uppercase())
}

/// A sentence as it is shown: without the sounds the voice may act out.
pub(crate) fn caption(text: &str) -> String {
    ["[chuckle]", "[laugh]", "[sigh]"]
        .iter()
        .fold(text.to_owned(), |text, sound| text.replace(sound, ""))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn a_caption_leaves_out_the_sounds() {
    assert_eq!(
        caption("Mostly at two a.m. [chuckle]"),
        "Mostly at two a.m."
    );
    assert_eq!(caption("[sigh] A list [a] stays."), "A list [a] stays.");
}

/// What `look` is asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Looking {
    pub(crate) picture: bool,
    /// Close in on this thing and its neighbours.
    pub(crate) at: Option<String>,
    /// Say what changed since the last look.
    pub(crate) since_last: bool,
    pub(crate) also: Also,
}

/// What else a `look` is asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Also {
    /// With `at` naming a diagram, give it back in the plan language.
    pub(crate) text: bool,
    /// List what was asked for and isn't there, though the agent was told of it before.
    pub(crate) not_there: bool,
}

/// How bad a problem is; the worst come first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Severity {
    High,
    Medium,
    Low,
}

/// Something wrong with the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Problem {
    /// Which rule it breaks, such as `overlap`.
    pub(crate) rule: &'static str,
    pub(crate) severity: Severity,
    /// The things involved.
    pub(crate) names: Vec<String>,
    /// Where on the drawing, such as "top left".
    pub(crate) at: &'static str,
    pub(crate) what: String,
    /// What the agent can do about it with its tools.
    pub(crate) fix: String,
}

/// About how many tokens a model reads in `text`: each run of letters and digits, and each mark of
/// punctuation. Counting characters would be wrong for the map, where a lone letter is a token.
#[cfg(test)]
pub(crate) fn tokens(text: &str) -> usize {
    let mut count: usize = 0;
    let mut in_word = false;
    for c in text.chars() {
        let word = c.is_alphanumeric();
        if (word && !in_word) || (!word && !c.is_whitespace()) {
            count = count.saturating_add(1);
        }
        in_word = word;
    }
    count
}

/// The most `say` calls that wait to be decided.
pub(crate) const MOST_SAYS: usize = 16;

/// The most of one thing's words that are quoted to the agent.
pub(crate) const MOST_QUOTED: usize = 80;

/// The board as `look` finds it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Look {
    /// The board as text: see `docs/text-map.md`.
    pub(crate) map: String,
    /// What changed since the last look, when that was asked for.
    pub(crate) changed: Option<Vec<String>>,
    pub(crate) pictures: Vec<Picture>,
    pub(crate) note: Option<String>,
    /// A diagram in the plan language, when that was asked for.
    pub(crate) text: Option<String>,
}
