//! The fixed plans.

use crate::domain::page::{Colour, Kind};
use crate::domain::talk::Wanted;

pub(super) enum Step {
    /// A plan under this name, then everything it lists is shown.
    Plan(&'static str, &'static str),
    /// One sentence drawn by hand, for what no plan covers.
    Draw(&'static str, &'static [Ask]),
}

pub(super) enum Ask {
    Circle(&'static str),
    Path(&'static str, &'static [[u16; 2]], u16, Option<&'static str>),
    Box(&'static str),
}

impl Ask {
    pub(super) fn want(&self) -> Wanted {
        let place = |of: Option<&'static str>| {
            of.map(|of| crate::domain::talk::Place {
                side: crate::domain::talk::Side::Over,
                of: of.to_owned(),
            })
        };
        let thing = |kind: Kind, label: &str| Wanted::Thing {
            kind,
            label: label.to_owned(),
            name: None,
            colour: Colour::Yellow,
            count: None,
            place: None,
        };
        match self {
            Self::Circle(label) => thing(Kind::Circle, label),
            Self::Box(label) => thing(Kind::Box, label),
            Self::Path(name, points, size, over) => Wanted::Path {
                points: points.to_vec(),
                size: *size,
                name: Some((*name).to_owned()),
                colour: Colour::Plain,
                place: place(*over),
            },
        }
    }
}

pub(in crate::app::pen) struct Case {
    pub(in crate::app::pen) name: &'static str,
    pub(super) held_out: bool,
    pub(super) steps: &'static [Step],
    /// The arrows that have to be there, by the names at their ends.
    pub(super) joined: &'static [(&'static str, &'static str)],
    /// The most faults and drawing past the words it has had, which it may not exceed.
    pub(super) faults: usize,
    pub(super) silence_ms: u64,
}

const INSTAGRAM: &str = r#"flowchart LR
  title Instagram
  user@{ shape: person, label: "Person" }
  app@{ shape: phone, label: "App" }
  subgraph edge [Edge]
    cdn@{ shape: cloud, label: "CDN" }
    lb[Load balancer]
    gw[API gateway]
  end
  subgraph services [Services]
    post[Post service]
    feed[Feed service]
    story[Story service]
    social[Follow service]
    notify[Notifications]
  end
  subgraph async [Async]
    uploads[[Upload queue]]
    fanout[[Fan-out queue]]
    resize[Image worker]
    fan[Feed worker]
  end
  subgraph data [Data]
    media[/Photo storage/]
    posts[(Posts)]
    graphdb[(Follows)]
    feeds{{Feed cache}}
    stories{{Story cache}}
    search[(Search index)]
  end
  user --> app
  app -->|photos| cdn
  app --> lb
  lb --> gw
  gw -->|post a photo| post
  post --> media
  post --> posts
  post --> uploads
  uploads --> resize
  resize --> media
  post --> fanout
  fanout --> fan
  fan --> graphdb
  fan --> feeds
  gw -->|home| feed
  feed --> feeds
  feed --> posts
  gw -->|stories| story
  story --> stories
  gw --> social
  social --> graphdb
  fan --> notify
  post -.-> search
  cdn --> media
"#;

const BIGGER: &str = r#"flowchart LR
  title Instagram
  user@{ shape: person, label: "Person" }
  app@{ shape: phone, label: "App" }
  subgraph edge [Edge]
    cdn@{ shape: cloud, label: "CDN" }
    lb[Load balancer]
    gw[API gateway]
    limit[Rate limiter]:::red
  end
  subgraph services [Services]
    post[Post service]
    feed[Feed service]
    story[Story service]
    social[Follow service]
    notify[Notifications]
  end
  subgraph async [Async]
    uploads[[Upload queue]]
    fanout[[Fan-out queue]]
    resize[Image worker]
    fan[Feed worker]
  end
  subgraph data [Data]
    media[/Photo storage/]
    posts[(Posts, sharded)]
    graphdb[(Follows)]
    feeds{{Feed cache}}
    stories{{Story cache}}
    search[(Search index)]
    replicas[(Read replicas)]
  end
  user --> app
  app -->|photos| cdn
  app --> lb
  lb --> limit
  limit --> gw
  gw -->|post a photo| post
  post --> media
  post --> posts
  post --> uploads
  uploads --> resize
  resize --> media
  post --> fanout
  fanout --> fan
  fan --> graphdb
  fan --> feeds
  gw -->|home| feed
  feed --> feeds
  feed --> replicas
  posts --> replicas
  gw -->|stories| story
  story --> stories
  gw --> social
  social --> graphdb
  fan --> notify
  post -.-> search
  cdn --> media
"#;

const TIKTOK: &str = r#"flowchart TB
  title TikTok: upload and For You
  phone@{ shape: phone, label: "Creator" }
  subgraph up [Upload]
    api[Upload API]
    raw[/Raw video/]
    jobs[[Transcode queue]]
    enc[Transcoder]
    check{Safe to show?}
  end
  subgraph rec [For You]
    events[[Watch events]]
    feats[(Features)]
    rank[Ranking model]
    cands[Candidates]
    fy[Feed API]
  end
  store[/Videos/]
  cdn@{ shape: cloud, label: "CDN" }
  viewer@{ shape: phone, label: "Viewer" }
  phone --> api
  api --> raw
  api --> jobs
  jobs --> enc
  enc --> check
  check -->|yes| store
  check -->|no| raw
  store --> cdn
  cdn --> viewer
  viewer -->|swipes| events
  events --> feats
  feats --> rank
  cands --> rank
  rank --> fy
  fy -->|next videos| viewer
"#;

const PLAYBACK: &str = r"sequenceDiagram
  title From phone to playback
  actor C as Creator
  participant A as Upload API
  participant S as Storage
  participant T as Transcoder
  actor V as Viewer
  C->>+A: start upload
  A-->>C: upload link
  C->>S: video in parts
  C->>A: done
  A->>-T: transcode
  activate T
  T->>S: several qualities
  Note over T,S: only then is it listed
  deactivate T
  alt passes the check
    T->>A: publish
  else fails
    T-->>C: rejected
  end
  V->>S: play
  loop every few seconds
    S-->>V: next segment
  end
";

const TABLES: &str = r"erDiagram
  title Posts, likes, follows, comments
  USER {
    uuid id PK
    string handle
    string bio
  }
  POST {
    uuid id PK
    uuid author_id FK
    string photo_url
    time created_at
  }
  COMMENT {
    uuid id PK
    uuid post_id FK
    uuid author_id FK
    string text
  }
  LIKE {
    uuid user_id PK
    uuid post_id PK
  }
  FOLLOW {
    uuid follower_id PK
    uuid followee_id PK
  }
  USER ||--o{ POST : writes
  USER ||--o{ COMMENT : writes
  POST ||--o{ COMMENT : has
  USER ||--o{ LIKE : gives
  POST ||--o{ LIKE : gets
  USER ||--o{ FOLLOW : follows
  USER ||--o{ FOLLOW : followed
";

const ORDER: &str = r"stateDiagram-v2
  title An order
  [*] --> Placed
  Placed --> Paid: payment taken
  Placed --> Cancelled: gives up
  Paid --> Packed
  Paid --> Cancelled: out of stock
  Packed --> Shipped
  Shipped --> Delivered
  Delivered --> Refunded: sent back
  Cancelled --> Refunded: had paid
  Delivered --> [*]
  Refunded --> [*]
  Cancelled --> [*]
";

const HOME: &str = r"screen phone
  title Home screen
  bar Instagram
  circles You | Ada | Bo | Cy
  heading ada.lovelace
  image Photo
  buttons Like | Comment | Share
  text 1,204 likes
  text Ada: first engine of the day
  field Add a comment
  tabs Home | Search | Post | Me
";

const TAP: &str = r"sequenceDiagram
  title Tapping like
  actor P as Person
  participant A as App
  participant S as Like service
  participant Q as Queue
  P->>A: taps like
  A-->>P: heart turns red at once
  A->>+S: POST like
  S->>Q: tell the author
  S-->>-A: saved
  opt the network is down
    A-->>P: heart goes back
  end
";

const TOWN: &str = r#"flowchart TB
  title A small town
  subgraph north [North of the river]
    church((Church))
    school[School]
    bakery[Bakery]
  end
  river@{ shape: stadium, label: "River" }:::blue
  subgraph south [South of the river]
    station[Station]
    market[Market square]
    park((Park)):::green
  end
  church --- school
  school --- bakery
  bakery -->|bridge| market
  station --- market
  market --- park
  north --- river
  river --- south
"#;

const GRID: &str = r"grid
  title Where to keep the feed
  columns: Postgres | Redis | Cassandra
  Reads: joins work | very fast | by key only
  Writes: one primary | in memory | many nodes
  Cost: low | memory is dear | many machines
";

const STORY: &str = r"timeline
  title Instagram's features
  section Photos
  2010 : Square photos : Filters
  2013 : Video
  section Stories
  2016 : Stories : Ranked feed
  2018 : IGTV
  2020 : Reels
  2023 : Threads
";

const TWO_BY_TWO: &str = r"quadrantChart
  title What to build first
  x-axis Easy --> Hard
  y-axis Little value --> Much value
  quadrant-1 Plan
  quadrant-2 Do now
  quadrant-3 Skip
  quadrant-4 Later
  Cache: [0.2, 0.8]
  Sharding: [0.85, 0.75]
  Dark mode: [0.25, 0.3]
  Own CDN: [0.9, 0.15]
";

const BALANCED: &str = r"flowchart LR
  title Three API servers
  lb[Load balancer]
  subgraph api [API servers]
    a1[API 1]
    a2[API 2]
    a3[API 3]
  end
  db[(Posts)]
  lb -->|requests| a1
  lb -->|requests| a2
  lb -->|requests| a3
  api -->|reads| db
";

const REPLICAS: &str = r"flowchart LR
  title A primary and its replicas
  api[API]
  subgraph db [Posts database]
    p[(Primary)]
    r1[(Replica 1)]
    r2[(Replica 2)]
  end
  api -->|writes| p
  p -->|copies| r1
  p -->|copies| r2
";

const SHARDS: &str = r"flowchart LR
  title Users split in three
  api[API]
  subgraph db [Users database]
    s1[(A to H)]
    s2[(I to P)]
    s3[(Q to Z)]
  end
  api -->|A to H| s1
  api -->|I to P| s2
  api -->|Q to Z| s3
";

const EAR: &[[u16; 2]] = &[[100, 900], [250, 100], [520, 600]];
const OTHER_EAR: &[[u16; 2]] = &[[480, 600], [750, 100], [900, 900]];
const WHISKERS: &[[u16; 2]] = &[[0, 300], [380, 450], [620, 450], [1000, 300]];
const SLICE: &[[u16; 2]] = &[
    [500, 500],
    [500, 20],
    [500, 500],
    [960, 350],
    [500, 500],
    [780, 890],
    [500, 500],
    [220, 890],
    [500, 500],
    [40, 350],
    [500, 500],
];

pub(in crate::app::pen) const CASES: &[Case] = &[
    Case {
        name: "Instagram, then 100 times",
        held_out: false,
        steps: &[
            Step::Plan("Instagram", INSTAGRAM),
            Step::Plan("Instagram", BIGGER),
        ],
        joined: &[
            ("App", "CDN"),
            ("Post service", "Upload queue"),
            ("Feed service", "Read replicas"),
            ("Load balancer", "Rate limiter"),
        ],
        faults: 0,
        silence_ms: 6_000,
    },
    Case {
        name: "TikTok upload and feed",
        held_out: true,
        steps: &[
            Step::Plan("TikTok", TIKTOK),
            Step::Plan("Playback", PLAYBACK),
        ],
        joined: &[
            ("Creator", "Upload API"),
            ("Ranking model", "Feed API"),
            ("Upload API", "Creator"),
            ("Storage", "Viewer"),
        ],
        faults: 2,
        silence_ms: 6_000,
    },
    Case {
        name: "Tables",
        held_out: true,
        steps: &[Step::Plan("Tables", TABLES)],
        joined: &[("USER", "POST"), ("POST", "COMMENT"), ("POST", "LIKE")],
        faults: 2,
        silence_ms: 6_000,
    },
    Case {
        name: "Order states",
        held_out: false,
        steps: &[Step::Plan("Order", ORDER)],
        joined: &[
            ("Placed", "Paid"),
            ("Paid", "Cancelled"),
            ("Delivered", "Refunded"),
        ],
        faults: 0,
        silence_ms: 6_000,
    },
    Case {
        name: "Home screen and like",
        held_out: false,
        steps: &[Step::Plan("Home", HOME), Step::Plan("Like", TAP)],
        joined: &[("Person", "App"), ("App", "Like service")],
        faults: 0,
        silence_ms: 6_000,
    },
    Case {
        name: "Town, cat and pie",
        held_out: true,
        steps: &[
            Step::Plan("Town", TOWN),
            Step::Draw("Here is a cat, its head first.", &[Ask::Circle("Cat")]),
            Step::Draw(
                "Two ears on top.",
                &[
                    Ask::Path("left ear", EAR, 100, None),
                    Ask::Path("right ear", OTHER_EAR, 100, None),
                ],
            ),
            Step::Draw(
                "And whiskers.",
                &[Ask::Path("whiskers", WHISKERS, 200, None)],
            ),
            Step::Draw(
                "A pie cut in five.",
                &[Ask::Path("pie", SLICE, 240, None), Ask::Box("five slices")],
            ),
        ],
        joined: &[("Bakery", "Market square")],
        faults: 4,
        silence_ms: 6_000,
    },
    Case {
        name: "Copies and what splits",
        held_out: false,
        steps: &[
            Step::Plan("Balanced", BALANCED),
            Step::Plan("Replicas", REPLICAS),
            Step::Plan("Shards", SHARDS),
        ],
        joined: &[
            ("Load balancer", "API 3"),
            ("Primary", "Replica 2"),
            ("API", "Q to Z"),
        ],
        faults: 0,
        silence_ms: 6_000,
    },
];

/// One of each kind, for the browser tests.
pub(in crate::app::pen) const BROWSER: &[Case] = &[
    Case {
        name: "flowchart",
        held_out: false,
        steps: &[Step::Plan(
            "Shapes",
            r#"flowchart LR
  u@{ shape: person, label: "Person" } --> p@{ shape: phone, label: "Phone" }
  p --> b@{ shape: browser, label: "Browser" }
  subgraph back [Back end]
    s[Service] --> d[(Database)]
    s --> q[[Queue]]
    s --> c{{Cache}}
  end
  b -->|calls| s
  d -.-> f[/Storage/]
  q --> k@{ shape: cloud, label: "Cloud" }
  k --> e([Done])
"#,
        )],
        joined: &[],
        faults: 9,
        silence_ms: 9_000,
    },
    Case {
        name: "sequence",
        held_out: false,
        steps: &[Step::Plan("Like", TAP)],
        joined: &[],
        faults: 9,
        silence_ms: 9_000,
    },
    Case {
        name: "tables",
        held_out: false,
        steps: &[Step::Plan("Tables", TABLES)],
        joined: &[],
        faults: 9,
        silence_ms: 9_000,
    },
    Case {
        name: "states",
        held_out: false,
        steps: &[Step::Plan("Order", ORDER)],
        joined: &[],
        faults: 9,
        silence_ms: 9_000,
    },
    Case {
        name: "timeline",
        held_out: false,
        steps: &[Step::Plan("Story", STORY)],
        joined: &[],
        faults: 9,
        silence_ms: 9_000,
    },
    Case {
        name: "screen",
        held_out: false,
        steps: &[Step::Plan("Home", HOME)],
        joined: &[],
        faults: 9,
        silence_ms: 9_000,
    },
    Case {
        name: "grid",
        held_out: false,
        steps: &[Step::Plan("Stores", GRID)],
        joined: &[],
        faults: 9,
        silence_ms: 9_000,
    },
    Case {
        name: "two by two",
        held_out: false,
        steps: &[Step::Plan("First", TWO_BY_TWO)],
        joined: &[],
        faults: 9,
        silence_ms: 9_000,
    },
];
