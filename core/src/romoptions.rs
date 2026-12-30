//! Settings an exported ROM has on pages of its own in the game's Options
//! screen (core/rom/options.c). The maker of a mod picks which, and what each
//! starts as. The picks are lines of `kenon_rom.txt`: `<setting> = <choice>`.

use std::collections::BTreeMap;
use std::io;

use serde::Serialize;

use crate::project::Project;
use crate::romeffects::column;

/// kenon's note of the picks.
pub(crate) const PICKS: &str = "kenon_rom.txt";
const REAL_MAPS: &str = "battle_backdrop";
/// Rows of a page.
const ROWS: usize = 5;

/// English, French, German, Italian, Spanish.
type Words = [&'static str; 5];

struct Setting {
    key: &'static str,
    /// Its name and use in kenon.
    name: &'static str,
    note: &'static str,
    /// `OPTION_...` in core/rom/kenon.h.
    id: u8,
    /// Where it is in the two bytes the game saves, and how many bits. Never
    /// changed: a player's save goes from one export to the next.
    at: (u8, u8),
    label: Words,
    help: Words,
    /// Its choices' keys and names, the first is the game as it was.
    choices: &'static [(&'static str, Words)],
}

const OFF_ON: [(&str, Words); 2] = [
    ("off", ["OFF", "NON", "AUS", "NO", "NO"]),
    ("on", ["ON", "OUI", "AN", "SÌ", "SÍ"]),
];
const GAME_PAGE: Words = ["GAME", "JEU", "SPIEL", "GIOCO", "JUEGO"];
const OUR_PAGE: Words = ["EXTRAS", "EXTRAS", "EXTRAS", "EXTRA", "EXTRAS"];

const SETTINGS: [Setting; 7] = [
    Setting {
        key: "instant_text",
        name: "Instant text",
        note: "Shows each page of text at once.",
        id: 1,
        at: (0, 1),
        label: [
            "INSTANT TEXT",
            "TEXTE INSTANTANÉ",
            "SOFORTTEXT",
            "TESTO IMMEDIATO",
            "TEXTO INMEDIATO",
        ],
        help: [
            "You can choose to see each page of\ntext at once.",
            "Vous pouvez choisir d'afficher chaque\npage de texte d'un seul coup.",
            "Wähle, ob jede Textseite sofort\nvollständig erscheinen soll.",
            "Scegli se vedere subito ogni pagina\ndi testo per intero.",
            "Elige si quieres ver cada página\nde texto completa al instante.",
        ],
        choices: &OFF_ON,
    },
    Setting {
        key: "move_colors",
        name: "Move colors",
        note: "Colors a move's name by its type in battle messages.",
        id: 2,
        at: (1, 1),
        label: [
            "MOVE COLORS",
            "COULEUR CAPACITÉ",
            "ATTACKENFARBEN",
            "COLORI MOSSE",
            "COLOR MOVIMIENTO",
        ],
        help: [
            "You can choose to color the names of\nmoves by type in battle.",
            "Vous pouvez choisir de colorer les noms\ndes capacités selon leur type.",
            "Wähle, ob Attackennamen im Kampf die\nFarbe ihres Typs haben sollen.",
            "Scegli se colorare i nomi delle mosse\nin base al tipo durante le lotte.",
            "Elige si los nombres de los movimientos\ntienen el color de su tipo.",
        ],
        choices: &OFF_ON,
    },
    Setting {
        key: "effect_colors",
        name: "Effect colors",
        note: "Colors the messages that say how effective a move was.",
        id: 3,
        at: (2, 1),
        label: [
            "EFFECT COLORS",
            "COULEUR EFFICAC.",
            "EFFEKTFARBEN",
            "COLORI EFFICACIA",
            "COLOR EFICACIA",
        ],
        help: [
            "You can choose to color the messages that\ntell how effective a move was.",
            "Vous pouvez choisir de colorer les messages\nsur l'efficacité des capacités.",
            "Wähle, ob Meldungen zur Wirksamkeit einer\nAttacke farbig sein sollen.",
            "Scegli se colorare i messaggi\nsull'efficacia delle mosse.",
            "Elige si los mensajes sobre la eficacia\nde un movimiento tienen color.",
        ],
        choices: &OFF_ON,
    },
    Setting {
        key: "training",
        name: "EV and IV summary",
        note: "L and R on a Pokémon's stats page show its EVs and IVs.",
        id: 4,
        at: (3, 1),
        label: [
            "EV/IV SUMMARY",
            "RÉSUMÉ EV/IV",
            "EV/IV-BERICHT",
            "INFO EV/IV",
            "DATOS EV/IV",
        ],
        help: [
            "You can choose to see EVs and IVs with\nL and R on a Pokémon's stats page.",
            "Vous pouvez choisir de voir les EV et IV\navec L et R sur la page des stats.",
            "Wähle, ob L und R auf der Statusseite\nEV und IV anzeigen sollen.",
            "Scegli se vedere EV e IV con L e R\nnella pagina delle statistiche.",
            "Elige si L y R muestran los EV e IV\nen la página de características.",
        ],
        choices: &OFF_ON,
    },
    Setting {
        key: "transitions",
        name: "Map transitions",
        note: "Fast shortens the wait at doors and map changes. Seamless also skips the fade to black.",
        id: 5,
        at: (4, 2),
        label: [
            "MAP TRANSITIONS",
            "TRANSITIONS CARTE",
            "KARTENÜBERGÄNGE",
            "TRANSIZIONI MAPPA",
            "TRANSICIONES MAPA",
        ],
        help: [
            "Seamless skips the fade to black\nat doors and map changes.",
            "Fluide supprime le fondu au noir\naux portes et entre les cartes.",
            "Nahtlos lässt das Abblenden an Türen\nund beim Kartenwechsel weg.",
            "Continuo salta la dissolvenza in nero\na porte e cambi di mappa.",
            "Continuo omite el fundido a negro\nen puertas y cambios de mapa.",
        ],
        choices: &[
            ("original", ["ORIGINAL", "ORIGINAL", "ORIGINAL", "ORIGINALE", "ORIGINAL"]),
            ("fast", ["FAST", "RAPIDE", "SCHNELL", "RAPIDO", "RÁPIDO"]),
            ("seamless", ["SEAMLESS", "FLUIDE", "NAHTLOS", "CONTINUO", "CONTINUO"]),
        ],
    },
    Setting {
        key: REAL_MAPS,
        name: "Battle backdrop",
        note: "Real map: battles stand where they start. The first export can take several hours.",
        id: 6,
        at: (6, 1),
        label: [
            "BATTLE BACKDROP",
            "DÉCOR DE COMBAT",
            "KAMPFKULISSE",
            "SFONDO LOTTA",
            "FONDO DE COMBATE",
        ],
        help: [
            "You can choose to battle on the map,\nright where the battle starts.",
            "Vous pouvez choisir de combattre sur\nla carte, là où le combat commence.",
            "Wähle, ob Kämpfe auf der Karte dort\nstattfinden, wo sie beginnen.",
            "Scegli se lottare sulla mappa,\nproprio dove inizia la lotta.",
            "Elige si quieres combatir en el mapa,\njusto donde empieza el combate.",
        ],
        choices: &[
            ("original", ["ORIGINAL", "ORIGINAL", "ORIGINAL", "ORIGINALE", "ORIGINAL"]),
            ("real map", ["REAL MAP", "CARTE", "KARTE", "MAPPA", "MAPA"]),
        ],
    },
    Setting {
        key: "shadows",
        name: "Shadows",
        note: "Sun: shadows turn with the sun and moon in outdoor battles on the real map.",
        id: 7,
        at: (7, 1),
        label: ["SHADOWS", "OMBRES", "SCHATTEN", "OMBRE", "SOMBRAS"],
        help: [
            "You can choose to have shadows turn\nwith the sun and moon.",
            "Vous pouvez choisir des ombres qui\nsuivent le soleil et la lune.",
            "Wähle, ob Schatten dem Stand von\nSonne und Mond folgen sollen.",
            "Scegli se le ombre devono seguire\nil sole e la luna.",
            "Elige si las sombras siguen el sol\ny la luna.",
        ],
        choices: &[
            ("original", ["ORIGINAL", "ORIGINAL", "ORIGINAL", "ORIGINALE", "ORIGINAL"]),
            ("sun", ["SUN", "SOLEIL", "SONNE", "SOLE", "SOL"]),
        ],
    },
];

/// A setting as the export's window shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub key: &'static str,
    pub name: &'static str,
    pub note: &'static str,
    pub choices: Vec<&'static str>,
    /// The choice it starts as; None when the ROM does not have it.
    pub start: Option<usize>,
}

fn picks(project: &Project) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(project.root.join(PICKS)).unwrap_or_default();
    let lines = text.lines().filter_map(|l| l.split_once('='));
    lines
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

fn start(setting: &Setting, picks: &BTreeMap<String, String>) -> Option<usize> {
    let choice = picks.get(setting.key)?;
    setting.choices.iter().position(|c| c.0 == choice)
}

pub fn list(project: &Project) -> Vec<Pick> {
    let picks = picks(project);
    let pick = |s: &Setting| Pick {
        key: s.key,
        name: s.name,
        note: s.note,
        choices: s.choices.iter().map(|c| c.0).collect(),
        start: start(s, &picks),
    };
    SETTINGS.iter().map(pick).collect()
}

/// Puts a setting in the exported ROM with what it starts as, or takes it out.
pub fn set(project: &Project, key: &str, start: Option<usize>) -> io::Result<()> {
    let unknown = || io::Error::new(io::ErrorKind::InvalidInput, "No such setting.");
    let setting = SETTINGS.iter().find(|s| s.key == key).ok_or_else(unknown)?;
    let mut all = picks(project);
    match start {
        Some(i) => {
            let choice = setting.choices.get(i).ok_or_else(unknown)?.0;
            all.insert(key.into(), choice.into());
        }
        None => {
            all.remove(key);
        }
    }
    let path = project.root.join(PICKS);
    if all.is_empty() {
        return if path.is_file() {
            std::fs::remove_file(path)
        } else {
            Ok(())
        };
    }
    let mut text =
        String::from("# Written by kenon: settings on the Options screen of an exported ROM.\n");
    for (key, choice) in all {
        text.push_str(&format!("{key} = {choice}\n"));
    }
    std::fs::write(path, text)
}

/// Whether the ROM can have its battles on the map.
pub(crate) fn real_maps(project: &Project) -> bool {
    picks(project).contains_key(REAL_MAPS)
}

/// Whether the ROM has a setting that needs the types' colors.
pub(crate) fn colors(project: &Project) -> bool {
    let picks = picks(project);
    let mut own = SETTINGS.iter().filter(|s| start(s, &picks).is_some());
    own.any(|s| ["move_colors", "effect_colors"].contains(&s.key))
}

/// A setting of the mod itself that its rules read (`crate::romrules`).
pub(crate) struct Own {
    pub label: String,
    pub help: String,
    /// Its name in the save's store.
    pub store: u32,
    pub least: i32,
    pub count: u16,
    pub start: u16,
    /// Empty for a switch and for a number.
    pub names: Vec<String>,
    pub switch: bool,
}

/// The most of them the screen keeps (`OWN_MOST` in core/rom/options.c).
pub(crate) const OWN: usize = 64;
/// Letters that fit in a row's label, and in a line of the help.
const LABEL: usize = 16;
const HELP: usize = 38;

/// A label cut after a word, with the game's dots.
fn short(label: &str) -> String {
    if label.chars().count() <= LABEL {
        return label.into();
    }
    let cut: String = label.chars().take(LABEL - 1).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |c| c.0);
    format!("{cut}…")
}

/// A text in the two lines the help has.
fn lines(text: &str) -> String {
    let mut out = vec![String::new()];
    for word in text.split_whitespace() {
        let line = out.last_mut().unwrap();
        if line.is_empty() {
            line.push_str(word);
        } else if line.chars().count() + 1 + word.chars().count() <= HELP {
            line.push(' ');
            line.push_str(word);
        } else {
            out.push(word.into());
        }
    }
    out.truncate(2);
    out.join("\n")
}

/// The texts behind the rows, and the lists of where a setting's names are.
struct Texts {
    at: usize,
    bytes: Vec<u8>,
}

impl Texts {
    fn list(&mut self, units: impl Iterator<Item = u16>) -> u16 {
        let at = self.at + self.bytes.len();
        self.bytes.extend(units.flat_map(u16::to_le_bytes));
        at as u16
    }

    fn text(&mut self, words: &str) -> u16 {
        let line = |c| if c == u16::from(b'\n') { 0xFFFE } else { c };
        self.list(words.encode_utf16().map(line).chain([0xFFFF]))
    }

    fn names<'a>(&mut self, names: impl Iterator<Item = &'a str>) -> u16 {
        let at: Vec<u16> = names.map(|n| self.text(n)).collect();
        self.list(at.into_iter())
    }
}

/// `struct Option` rows of core/rom/kenon.h, the first for the game's own
/// page, then the lists of names and the texts; and how many rows.
pub(crate) fn table(project: &Project, language: &str, own: &[Own]) -> (Vec<u8>, u32) {
    const SIZE: usize = 24;
    let picks = picks(project);
    let mine = SETTINGS.iter().filter_map(|s| Some((s, start(s, &picks)?)));
    let mine: Vec<_> = mine.collect();
    if mine.is_empty() && own.is_empty() {
        return (Vec::new(), 0);
    }
    let count = 1 + mine.len() + own.len();
    let word = column(language);
    let mut texts = Texts {
        at: count * SIZE,
        bytes: Vec::new(),
    };
    let row = |head: [u8; 4], words: [u16; 6], least: i32, store: u32| {
        let mut out = head.to_vec();
        out.extend(words.iter().flat_map(|t| t.to_le_bytes()));
        out.extend(least.to_le_bytes());
        out.extend(store.to_le_bytes());
        out
    };
    let mut rows = row([0; 4], [0, 0, texts.text(GAME_PAGE[word]), 0, 0, 0], 0, 0);
    let title = texts.text(OUR_PAGE[word]);
    let pages = mine.len().div_ceil(ROWS);
    for (i, (s, start)) in mine.into_iter().enumerate() {
        let names = texts.names(s.choices.iter().map(|c| c.1[word]));
        let (label, help) = (texts.text(s.label[word]), texts.text(s.help[word]));
        let head = [s.id, (i / ROWS) as u8 + 1, s.at.0, s.at.1];
        let words = [
            s.choices.len() as u16,
            start as u16,
            title,
            label,
            help,
            names,
        ];
        rows.extend(row(head, words, 0, 0));
    }
    let title = texts.text(&project.manifest.name);
    let switch = texts.names(OFF_ON.iter().map(|c| c.1[word]));
    for (i, s) in own.iter().enumerate() {
        let names = match (s.switch, s.names.is_empty()) {
            (true, _) => switch,
            (_, true) => 0,
            _ => texts.names(s.names.iter().map(String::as_str)),
        };
        let help = match s.help.is_empty() {
            true => s.label.clone(),
            false => s.help.clone(),
        };
        let words = [
            s.count,
            s.start,
            title,
            texts.text(&short(&s.label)),
            texts.text(&lines(&help)),
            names,
        ];
        let head = [0, (pages + i / ROWS) as u8 + 1, 0, u8::from(s.switch)];
        rows.extend(row(head, words, s.least, s.store));
    }
    rows.extend(texts.bytes);
    (rows, count as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_have_bits_of_their_own() {
        let mut taken = 0u32;
        for s in &SETTINGS {
            let bits = ((1 << s.at.1) - 1) << s.at.0;
            assert_eq!(taken & bits, 0, "{}", s.key);
            assert!(s.choices.len() <= 4 && s.choices.len() <= 1 << s.at.1);
            taken |= bits;
        }
        assert!(taken <= 0xFFFF);
    }

    #[test]
    fn picks_are_kept_and_become_a_table() {
        let dir = std::env::temp_dir().join(format!("kenon-romoptions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let project = Project::create(&dir, "Options", None).unwrap();
        assert_eq!(table(&project, "en", &[]), (Vec::new(), 0));
        set(&project, "instant_text", Some(1)).unwrap();
        assert_eq!(list(&project)[0].start, Some(1));
        assert!(project.changes().is_empty());
        let (bytes, count) = table(&project, "de", &[]);
        assert_eq!((count, &bytes[24..32]), (2, &[1, 1, 0, 1, 2, 0, 1, 0][..]));
        let at = u16::from_le_bytes([bytes[34], bytes[35]]) as usize;
        let units = bytes[at..].as_chunks::<2>().0.iter();
        let label: Vec<u16> = units.map(|b| u16::from_le_bytes(*b)).take(11).collect();
        assert_eq!(String::from_utf16_lossy(&label[..10]), "SOFORTTEXT");
        assert_eq!(label[10], 0xFFFF);
        assert!(set(&project, "nothing", Some(0)).is_err());
        assert!(set(&project, "instant_text", Some(2)).is_err());
        set(&project, "instant_text", None).unwrap();
        assert!(!dir.join(PICKS).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
