//! Plans made at random from a seed, so that a failure can be made again.

pub(crate) struct Random(u64);

fn line(text: &mut String, more: &str) {
    text.push_str(more);
    text.push('\n');
}

const WORDS: [&str; 16] = [
    "Feed",
    "service",
    "Posts",
    "Cache",
    "Media",
    "upload",
    "Ranking",
    "Notifications",
    "API",
    "gateway",
    "Search",
    "index",
    "Stories",
    "Users",
    "Likes",
    "queue",
];

impl Random {
    pub(crate) const fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub(crate) fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let n = u64::try_from(n.max(1)).unwrap_or(1);
        usize::try_from(self.0.checked_rem(n).unwrap_or(0)).unwrap_or(0)
    }

    fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of.get(self.below(of.len())).copied().unwrap_or("x")
    }

    fn words(&mut self, most: usize) -> String {
        let n = self.below(most).saturating_add(1);
        (0..n)
            .map(|_| self.pick(&WORDS))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub(crate) fn flowchart(&mut self) -> String {
        let n = self.below(56).saturating_add(5);
        self.flowchart_of(n)
    }

    /// Nodes in areas, some inside each other, and an arrow or so for each node.
    pub(super) fn flowchart_of(&mut self, n: usize) -> String {
        let mut text = format!("flowchart {}\n", self.pick(&["LR", "TB", "BT", "RL"]));
        let areas = self.below((n / 6).saturating_add(2));
        let mut next = 0_usize;
        for a in 0..areas {
            line(&mut text, &format!("  subgraph a{a} [{}]", self.words(2)));
            let nested = self.below(5) == 0;
            if nested {
                line(&mut text, &format!("  subgraph b{a} [{}]", self.words(2)));
            }
            for _ in 0..=self.below(4) {
                if next < n {
                    self.node(&mut text, next);
                    next = next.saturating_add(1);
                }
            }
            if nested {
                text.push_str("  end\n");
            }
            text.push_str("  end\n");
        }
        for i in next..n {
            self.node(&mut text, i);
        }
        for _ in 0..n {
            let from = self.below(n);
            // Mostly between parts written near each other, as people write them.
            let to = if self.below(4) == 0 {
                self.below(n)
            } else {
                from.saturating_add(self.below(6).saturating_add(1))
                    .checked_rem(n)
                    .unwrap_or(0)
            };
            if from == to {
                continue;
            }
            let arrow = self.pick(&["-->", "-->", "-.->", "<-->", "---"]);
            let label = if self.below(4) == 0 {
                format!("|{}|", self.words(2))
            } else {
                String::new()
            };
            line(&mut text, &format!("  n{from} {arrow}{label} n{to}"));
        }
        text
    }

    /// A flowchart with little room to spare: many arrows for its parts, long words on most,
    /// and areas in some.
    pub(super) fn dense(&mut self, n: usize) -> String {
        let mut text = format!("flowchart {}\n", self.pick(&["LR", "TB", "BT", "RL"]));
        let areas = if self.below(2) == 0 {
            0
        } else {
            self.below((n / 4).saturating_add(1))
        };
        let mut next = 0_usize;
        for a in 0..areas {
            line(&mut text, &format!("  subgraph a{a} [{}]", self.words(3)));
            for _ in 0..=self.below(4) {
                if next < n {
                    self.node(&mut text, next);
                    next = next.saturating_add(1);
                }
            }
            text.push_str("  end\n");
        }
        for i in next..n {
            self.node(&mut text, i);
        }
        for _ in 0..n.saturating_add(self.below(n)) {
            let (from, to) = (self.below(n), self.below(n));
            let label = if self.below(3) == 0 {
                String::new()
            } else {
                format!("|{}|", self.words(4))
            };
            line(&mut text, &format!("  n{from} -->{label} n{to}"));
        }
        text
    }

    /// One long way through 8 to 24 parts, across or down, at times with side branches, a way
    /// back, words on arrows and decisions, and no areas.
    pub(super) fn chain(&mut self) -> String {
        let n = self.below(17).saturating_add(8);
        let mut text = format!("flowchart {}\n", self.pick(&["LR", "TB"]));
        let (branches, backs, decides) =
            (self.below(2) == 0, self.below(2) == 0, self.below(3) == 0);
        let words = self.below(3);
        for i in 0..n {
            let label = self.words(3);
            let shape = if decides && i % 5 == 3 {
                "decision"
            } else {
                self.pick(&["service", "service", "database", "queue", "storage"])
            };
            line(
                &mut text,
                &format!("  n{i}@{{ shape: {shape}, label: \"{label}\" }}"),
            );
        }
        for i in 1..n {
            let label = if words > 0 && self.below(3) < words {
                format!("|{}|", self.words(3))
            } else {
                String::new()
            };
            // A side branch hangs off the part two back instead of the last one.
            let from = if branches && i > 2 && self.below(5) == 0 {
                i.saturating_sub(2)
            } else {
                i.saturating_sub(1)
            };
            line(&mut text, &format!("  n{from} -->{label} n{i}"));
        }
        if backs {
            let from = n.saturating_sub(1);
            let to = self.below(n / 2);
            let label = if words > 0 {
                format!("|{}|", self.words(2))
            } else {
                String::new()
            };
            line(&mut text, &format!("  n{from} -->{label} n{to}"));
        }
        text
    }

    fn node(&mut self, text: &mut String, i: usize) {
        let label = self.words(3);
        let shape = self.pick(&[
            "service", "service", "database", "queue", "cache", "storage", "cloud", "service",
            "phone", "browser", "decision", "circle", "stadium",
        ]);
        line(
            text,
            &format!("  n{i}@{{ shape: {shape}, label: \"{label}\" }}"),
        );
    }

    pub(super) fn sequence(&mut self) -> String {
        let people = self.below(5).saturating_add(2);
        let mut text = "sequenceDiagram\n".to_owned();
        for p in 0..people {
            let kind = self.pick(&["participant", "participant", "actor"]);
            line(&mut text, &format!("  {kind} p{p} as {}", self.words(2)));
        }
        let mut open: usize = 0;
        for _ in 0..self.below(20).saturating_add(2) {
            let (a, b) = (self.below(people), self.below(people));
            match self.below(10) {
                0 => {
                    line(&mut text, &format!("  Note over p{a}: {}", self.words(5)));
                }
                1 if open < 3 => {
                    let kind = self.pick(&["alt", "opt", "loop"]);
                    line(&mut text, &format!("  {kind} {}", self.words(2)));
                    line(&mut text, &format!("  p{a}->>p{b}: {}", self.words(3)));
                    open = open.saturating_add(1);
                }
                2 if open > 0 => {
                    text.push_str("  end\n");
                    open = open.saturating_sub(1);
                }
                _ => {
                    let arrow = self.pick(&["->>", "->>", "-->>", "-x", "->"]);
                    line(&mut text, &format!("  p{a}{arrow}p{b}: {}", self.words(4)));
                }
            }
        }
        text.push_str(&"  end\n".repeat(open));
        text
    }

    pub(super) fn tables(&mut self) -> String {
        let n = self.below(9).saturating_add(2);
        let mut text = "erDiagram\n".to_owned();
        for t in 0..n {
            line(&mut text, &format!("  T{t} {{\n    uuid id PK"));
            for c in 0..self.below(5) {
                line(&mut text, &format!("    string column_{c}"));
            }
            text.push_str("  }\n");
        }
        for t in 1..n {
            let other = self.below(t);
            let ends = self.pick(&["||--o{", "||--||", "}o--o{", "||..|{"]);
            line(
                &mut text,
                &format!("  T{other} {ends} T{t} : {}", self.words(2)),
            );
        }
        text
    }

    pub(super) fn states(&mut self) -> String {
        let n = self.below(9).saturating_add(3);
        let mut text = "stateDiagram-v2\n  [*] --> s0\n".to_owned();
        for s in 1..n {
            let from = self.below(s);
            line(&mut text, &format!("  s{from} --> s{s}: {}", self.words(2)));
        }
        for _ in 0..self.below(3) {
            let (a, b) = (self.below(n), self.below(n));
            if a != b {
                line(&mut text, &format!("  s{a} --> s{b}: {}", self.words(1)));
            }
        }
        line(&mut text, &format!("  s{} --> [*]", n.saturating_sub(1)));
        text
    }
}
