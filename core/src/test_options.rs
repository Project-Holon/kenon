//! What "Test in game" starts with: eidos's test switches (its
//! docs/test-switches.md) as choices. They change the mod's own test save.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Member {
    pub species: u16,
    pub form: u16,
    pub level: u8,
    pub shiny: bool,
    pub item: u16,
    /// 0: the move its level gives.
    pub moves: [u16; 4],
}

/// A battle the test goes straight into.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Battle {
    Wild { foe: Member },
    Trainer { id: u16 },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TestOptions {
    /// In place of the test save's party, when there are any.
    pub party: Vec<Member>,
    pub battle: Option<Battle>,
    /// Item and how many.
    pub items: Vec<(u16, u16)>,
    pub money: Option<u32>,
    pub badges: bool,
    pub national_dex: bool,
    /// Field moves work without a Pokemon that knows them.
    pub field_moves: bool,
    pub c_gear: bool,
    /// Event flags to set.
    pub flags: Vec<u16>,
    /// `<year>-<month>-<day> <hour>:<minute>`.
    pub clock: Option<String>,
}

impl Member {
    fn who(&self) -> String {
        let form = if self.form > 0 {
            format!(".{}", self.form)
        } else {
            String::new()
        };
        format!(
            "{}{form}{}",
            self.species,
            if self.shiny { "s" } else { "" }
        )
    }

    fn level(&self) -> u8 {
        self.level.clamp(1, 100)
    }
}

fn list<T: ToString>(all: impl IntoIterator<Item = T>) -> String {
    let all: Vec<String> = all.into_iter().map(|v| v.to_string()).collect();
    all.join(",")
}

impl TestOptions {
    /// The variables eidos reads.
    pub fn env(&self) -> Vec<(&'static str, String)> {
        let mut out: Vec<(&'static str, String)> = Vec::new();
        let party: Vec<&Member> = self
            .party
            .iter()
            .filter(|m| m.species > 0)
            .take(6)
            .collect();
        if !party.is_empty() {
            let all = party.iter().map(|m| format!("{}:{}", m.who(), m.level()));
            out.push(("EIDOS_DEBUG_PARTY", list(all)));
            out.push(("EIDOS_DEBUG_PARTY_COUNT", party.len().to_string()));
            // Theirs from the start, so they obey.
            out.push(("EIDOS_DEBUG_PARTY_OWN", "1".into()));
            if party.iter().any(|m| m.item > 0) {
                out.push(("EIDOS_DEBUG_HELD", list(party.iter().map(|m| m.item))));
            }
            let moves = party.iter().enumerate().flat_map(|(i, m)| {
                let given = m.moves.iter().enumerate().filter(|(_, v)| **v > 0);
                given.map(move |(slot, v)| format!("{i}:{v}:{slot}"))
            });
            let moves = list(moves);
            if !moves.is_empty() {
                out.push(("EIDOS_DEBUG_MOVES", moves));
            }
        }
        match &self.battle {
            Some(Battle::Wild { foe }) if foe.species > 0 => {
                let battle = format!("wild {} {}", foe.who(), foe.level());
                out.push(("EIDOS_DEBUG_BATTLE", battle));
                if foe.moves.iter().any(|m| *m > 0) {
                    out.push(("EIDOS_DEBUG_FOE_MOVES", list(foe.moves)));
                }
            }
            Some(Battle::Trainer { id }) if *id > 0 => {
                out.push(("EIDOS_DEBUG_BATTLE", format!("trainer {id}")));
            }
            _ => {}
        }
        let items = self.items.iter().filter(|(i, n)| *i > 0 && *n > 0);
        let items = list(items.map(|(i, n)| format!("{i}:{}", n.min(&999))));
        if !items.is_empty() {
            out.push(("EIDOS_DEBUG_ITEMS", items));
        }
        if let Some(money) = self.money {
            out.push(("EIDOS_DEBUG_MONEY", money.min(9_999_999).to_string()));
        }
        let flags = self.flags.iter().filter(|f| (1..2912).contains(*f));
        let flags = list(flags.map(|f| format!("{f:#x}")));
        if !flags.is_empty() {
            out.push(("EIDOS_DEBUG_FLAGS", flags));
        }
        for (on, name) in [
            (self.badges, "EIDOS_DEBUG_UNLOCK"),
            (self.national_dex, "EIDOS_DEBUG_DEX_NATIONAL"),
            (self.c_gear, "EIDOS_DEBUG_CGEAR"),
        ] {
            if on {
                out.push((name, "1".into()));
            }
        }
        if self.field_moves {
            out.push(("EIDOS_DEBUG_MOVE_KNOWN", "0".into()));
        }
        if let Some(clock) = self.clock.as_ref().filter(|c| is_clock(c)) {
            // eidos reads it with its seconds or not at all.
            let whole = clock.matches(':').count() == 2;
            out.push((
                "EIDOS_RTC",
                format!("{clock}{}", if whole { "" } else { ":00" }),
            ));
        }
        out
    }
}

fn is_clock(c: &str) -> bool {
    !c.is_empty()
        && c.len() <= 19
        && c.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | ' ' | 'T'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_as_switches() {
        assert!(TestOptions::default().env().is_empty());
        let mon = |species, level| Member {
            species,
            level,
            ..Member::default()
        };
        let o = TestOptions {
            party: vec![
                Member {
                    form: 17,
                    shiny: true,
                    item: 5,
                    ..mon(493, 50)
                },
                mon(0, 5),
                Member {
                    moves: [0, 585, 0, 33],
                    ..mon(25, 200)
                },
            ],
            battle: Some(Battle::Wild { foe: mon(765, 30) }),
            items: vec![(50, 5), (0, 3), (1, 2000)],
            flags: vec![0x961, 0, 5000],
            badges: true,
            clock: Some("2011-03-04 21:00; rm".into()),
            ..TestOptions::default()
        };
        let env = o.env();
        let get = |k: &str| env.iter().find(|e| e.0 == k).map(|e| e.1.as_str());
        assert_eq!(get("EIDOS_DEBUG_PARTY"), Some("493.17s:50,25:100"));
        assert_eq!(get("EIDOS_DEBUG_HELD"), Some("5,0"));
        assert_eq!(get("EIDOS_DEBUG_MOVES"), Some("1:585:1,1:33:3"));
        assert_eq!(get("EIDOS_DEBUG_BATTLE"), Some("wild 765 30"));
        assert_eq!(get("EIDOS_DEBUG_ITEMS"), Some("50:5,1:999"));
        assert_eq!(get("EIDOS_DEBUG_FLAGS"), Some("0x961"));
        assert_eq!(get("EIDOS_DEBUG_UNLOCK"), Some("1"));
        assert_eq!(get("EIDOS_RTC"), None, "not a clock");
        let clock = |c: &str| {
            let clock = Some(c.to_string());
            let o = TestOptions {
                clock,
                ..TestOptions::default()
            };
            o.env().remove(0).1
        };
        assert_eq!(clock("2011-07-04 21:00"), "2011-07-04 21:00:00");
        assert_eq!(clock("2011-07-04 21:00:30"), "2011-07-04 21:00:30");
    }
}
