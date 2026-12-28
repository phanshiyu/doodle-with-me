//! A diagram as it was written, before anything has a place.

use crate::domain::page::{Colour, Form, Head};

/// Which way a graph runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Direction {
    #[default]
    Down,
    Up,
    Right,
    Left,
}

impl Direction {
    pub(crate) const fn across(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum NodeShape {
    #[default]
    Service,
    Rounded,
    /// A start or end said with words, as `([Start])`.
    Stadium,
    Database,
    Queue,
    Cache,
    Storage,
    Cloud,
    Person,
    Phone,
    Browser,
    Circle,
    Decision,
    Text,
    /// The dot a state diagram starts at.
    Start,
    End,
}

impl NodeShape {
    pub(crate) const fn form(self) -> Option<Form> {
        match self {
            Self::Database => Some(Form::Database),
            Self::Queue => Some(Form::Queue),
            Self::Cache => Some(Form::Cache),
            Self::Storage => Some(Form::Storage),
            Self::Cloud => Some(Form::Cloud),
            Self::Person => Some(Form::Person),
            Self::Phone => Some(Form::Phone),
            Self::Browser => Some(Form::Browser),
            Self::Stadium => Some(Form::Pill),
            Self::Start => Some(Form::Start),
            Self::End => Some(Form::End),
            Self::Service | Self::Rounded | Self::Circle | Self::Decision | Self::Text => None,
        }
    }

    /// The colour a shape has when the plan gives none, the same for the whole call.
    pub(crate) const fn colour(self) -> Colour {
        match self {
            // Services blue, data green, queues yellow, and clients and the rest plain.
            Self::Service | Self::Rounded => Colour::Blue,
            Self::Database | Self::Storage | Self::Cache => Colour::Green,
            Self::Queue | Self::Decision => Colour::Yellow,
            Self::Browser
            | Self::Phone
            | Self::Stadium
            | Self::Cloud
            | Self::Person
            | Self::Circle
            | Self::Text
            | Self::Start
            | Self::End => Colour::Plain,
        }
    }

    /// The name used for it in the plan language, `@{ shape: ... }`.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::Rounded => "rounded",
            Self::Stadium => "stadium",
            Self::Database => "database",
            Self::Queue => "queue",
            Self::Cache => "cache",
            Self::Storage => "storage",
            Self::Cloud => "cloud",
            Self::Person => "person",
            Self::Phone => "phone",
            Self::Browser => "browser",
            Self::Circle => "circle",
            Self::Decision => "decision",
            Self::Text => "text",
            Self::Start => "start",
            Self::End => "end",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Node {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) shape: NodeShape,
    pub(crate) colour: Option<Colour>,
    /// The area it is in, by position in `Graph::areas`.
    pub(crate) area: Option<usize>,
    /// The columns of a table, or the lines under a title.
    pub(crate) rows: Vec<String>,
    /// How many of it, when it stands for several.
    pub(crate) count: Option<String>,
    /// The cells it was put in.
    pub(crate) at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Area {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) parent: Option<usize>,
    pub(crate) direction: Option<Direction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edge {
    /// The id of a node or of an area.
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) label: String,
    pub(crate) dashed: bool,
    pub(crate) tail: Head,
    pub(crate) head: Head,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Graph {
    pub(crate) direction: Direction,
    pub(crate) nodes: Vec<Node>,
    pub(crate) areas: Vec<Area>,
    pub(crate) edges: Vec<Edge>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Participant {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) actor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoteSide {
    Left,
    Right,
    Over,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlockKind {
    Alt,
    Opt,
    Loop,
    Par,
}

impl BlockKind {
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Alt => "alt",
            Self::Opt => "opt",
            Self::Loop => "loop",
            Self::Par => "par",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Message {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) text: String,
    pub(crate) dashed: bool,
    pub(crate) head: Head,
    /// `+` on the arrow: the receiver is busy from here.
    pub(crate) activate: bool,
    /// `-`: the sender is done.
    pub(crate) deactivate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event {
    Message(Message),
    Note {
        side: NoteSide,
        over: Vec<String>,
        text: String,
    },
    Open {
        kind: BlockKind,
        text: String,
    },
    /// `else` in an alt, `and` in a par.
    Else {
        text: String,
    },
    Close,
    Activate(String),
    Deactivate(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Sequence {
    pub(crate) people: Vec<Participant>,
    pub(crate) events: Vec<Event>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Period {
    pub(crate) label: String,
    pub(crate) events: Vec<String>,
    /// The section it is in, by position in `Timeline::sections`.
    pub(crate) section: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Timeline {
    pub(crate) sections: Vec<String>,
    pub(crate) periods: Vec<Period>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) head: String,
    pub(crate) cells: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Grid {
    pub(crate) columns: Vec<String>,
    pub(crate) rows: Vec<Row>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dot {
    pub(crate) label: String,
    /// In thousandths, left to right and bottom to top.
    pub(crate) x: u16,
    pub(crate) y: u16,
}

/// A two by two.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Quadrants {
    /// Low and high.
    pub(crate) x: [String; 2],
    pub(crate) y: [String; 2],
    /// Top right, top left, bottom left, bottom right, as Mermaid numbers them.
    pub(crate) names: [String; 4],
    pub(crate) dots: Vec<Dot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Device {
    #[default]
    Phone,
    Browser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Widget {
    /// The bar at the top.
    Bar,
    Text,
    Heading,
    Image,
    Field,
    Button,
    /// Several buttons side by side.
    Buttons,
    /// Rows under each other.
    List,
    /// Round pictures side by side, as stories.
    Circles,
    /// The bar at the bottom.
    Tabs,
}

impl Widget {
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Bar => "bar",
            Self::Text => "text",
            Self::Heading => "heading",
            Self::Image => "image",
            Self::Field => "field",
            Self::Button => "button",
            Self::Buttons => "buttons",
            Self::List => "list",
            Self::Circles => "circles",
            Self::Tabs => "tabs",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Element {
    pub(crate) widget: Widget,
    /// What is on it; several for buttons, lists, circles and tabs.
    pub(crate) words: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Screen {
    pub(crate) device: Device,
    pub(crate) elements: Vec<Element>,
}

/// One heading with its lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct List {
    pub(crate) heading: String,
    /// Each a line; a struck one begins with `~`.
    pub(crate) lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Body {
    Flow(Graph),
    State(Graph),
    Tables(Graph),
    Sequence(Sequence),
    Timeline(Timeline),
    Grid(Grid),
    Quadrants(Quadrants),
    Screen(Screen),
    /// Lists side by side.
    Lists(Vec<List>),
}

impl Default for Body {
    fn default() -> Self {
        Self::Flow(Graph::default())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Doc {
    pub(crate) title: Option<String>,
    pub(crate) body: Body,
}
