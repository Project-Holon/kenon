//! Adding sounds against the user's ROM. Set `KENON_ROM` to
//! run them; without it they pass without doing anything.

use std::sync::Arc;

use kenon_core::bridge::{Bridge, Member};
use kenon_core::catalog;
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::sdat::Kind;
use kenon_core::sound_add::{add_music, add_sound_effect};

fn bridge() -> Option<(Bridge, tempfile::TempDir)> {
    let path = std::env::var_os("KENON_ROM")?;
    let dir = tempfile::tempdir().unwrap();
    let project = Arc::new(Project::create(&dir.path().join("m"), "Test", None).unwrap());
    let bridge = Bridge::new(Rom::open(path.as_ref()).unwrap()).with_project(Some(project));
    Some((bridge, dir))
}

/// A mono 16-bit WAV of a sine wave.
fn sine(seconds: f64, rate: u32) -> Vec<u8> {
    let n = (seconds * rate as f64) as usize;
    let mut data = Vec::new();
    for i in 0..n {
        let v = (i as f64 * 440.0 * std::f64::consts::TAU / rate as f64).sin() * 0.6;
        data.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes());
    }
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&((36 + data.len()) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// Seconds in a WAV the bridge served.
fn wav_seconds(bytes: &[u8]) -> f64 {
    let rate = u32::from_le_bytes(bytes[24..28].try_into().unwrap()) as f64;
    let channels = u16::from_le_bytes(bytes[22..24].try_into().unwrap()) as f64;
    let data = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as f64;
    data / 2.0 / channels / rate
}

#[test]
fn a_sound_effect_is_added_and_plays() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let old = bridge.sdat().unwrap();
    let (seqs, banks, waves, files) = (
        old.count(Kind::Seq),
        old.count(Kind::Bank),
        old.count(Kind::WaveArc),
        old.file_count(),
    );
    let before = bridge.serve("sound/1379").unwrap().bytes.clone();

    let added = add_sound_effect(&bridge, "Test beep", &sine(0.75, 22050)).unwrap();
    assert_eq!(added.id, seqs);
    assert_eq!(added.name, "SEQ_SE_TEST_BEEP");

    let sdat = bridge.sdat().unwrap();
    assert_eq!(sdat.count(Kind::Seq), seqs + 1);
    assert_eq!(sdat.count(Kind::Bank), banks + 1);
    assert_eq!(sdat.count(Kind::WaveArc), waves + 1);
    assert_eq!(sdat.file_count(), files + 3);
    // Every old file is where it was, byte for byte, and still 32-aligned
    // as far as it was.
    for id in 0..files {
        assert_eq!(sdat.file(id), old.file(id), "file {id}");
    }
    for q in 0..seqs {
        assert_eq!(sdat.seq_record(q), old.seq_record(q), "sound {q}");
        assert_eq!(sdat.name(Kind::Seq, q), old.name(Kind::Seq, q));
    }
    assert_eq!(bridge.serve("sound/1379").unwrap().bytes, before);

    // It is listed as an effect and renders at the length given.
    let listed = catalog::sounds(&sdat);
    let me = listed.iter().find(|s| s.index == added.id).unwrap();
    assert_eq!((me.group, me.name.as_str()), ("effect", "SEQ_SE_TEST_BEEP"));
    let clip = bridge.serve(&format!("sound/{}", added.id)).unwrap();
    let seconds = wav_seconds(&clip.bytes);
    assert!((seconds - 0.75).abs() < 0.1, "{seconds}");
    assert!(clip.bytes[44..].iter().any(|&b| b != 0));
    // By name too.
    let by_name = bridge.serve("sound/SEQ_SE_TEST_BEEP").unwrap();
    assert_eq!(by_name.bytes, clip.bytes);

    // The same name twice, and a sound that cannot fit, are refused.
    assert!(add_sound_effect(&bridge, "test beep", &sine(0.5, 22050)).is_err());
    assert!(add_sound_effect(&bridge, "long", &sine(30.0, 22050)).is_err());

    // A second sound lands after the first.
    let second = add_sound_effect(&bridge, "Second", &sine(0.3, 44100)).unwrap();
    assert_eq!(second.id, seqs + 1);
    assert!(bridge.sdat().unwrap().file(files + 3).is_some());
    let again = bridge.serve(&format!("sound/{}", added.id)).unwrap();
    assert_eq!(again.bytes, clip.bytes);
}

#[test]
fn a_music_loop_is_added_and_plays() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let seqs = bridge.sdat().unwrap().count(Kind::Seq);
    let added = add_music(&bridge, "Test loop", &sine(2.0, 22050)).unwrap();
    assert_eq!(added.id, seqs);
    let sdat = bridge.sdat().unwrap();
    let me = catalog::sounds(&sdat)
        .into_iter()
        .find(|s| s.index == added.id)
        .unwrap();
    assert_eq!(me.group, "music");
    assert_eq!(sdat.seq_record(added.id).unwrap().player, 0);
    let clip = bridge.serve(&format!("sound/{}", added.id)).unwrap();
    assert!(wav_seconds(&clip.bytes) >= 1.9);
}

#[test]
fn a_new_cry_is_its_own_wave_archive() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let sdat = bridge.sdat().unwrap();
    let (waves, files) = (sdat.count(Kind::WaveArc), sdat.file_count());
    let template = sdat.wave_archive_file(1).unwrap().to_vec();
    let (slot, summary) =
        kenon_core::sound_add::add_cry(&bridge, "Voltwing", &sine(0.8, 22050)).unwrap();
    assert_eq!(slot, waves);
    assert_eq!(summary.format, "PCM8");
    let sdat = bridge.sdat().unwrap();
    assert_eq!(sdat.count(Kind::WaveArc), waves + 1);
    assert_eq!(sdat.file_count(), files + 1);
    assert_eq!(sdat.name(Kind::WaveArc, slot), Some("WAVE_CRY_VOLTWING"));
    // The game's cries are untouched; the new one has the game's cry shape
    // (one wave) and is not the template.
    assert_eq!(sdat.wave_archive_file(1).unwrap(), &template[..]);
    let new = sdat.wave_archive_file(slot).unwrap();
    assert_eq!(&new[..4], b"SWAR");
    assert_ne!(new, &template[..]);
    // A second cry of the same name is refused, a long one is refused.
    assert!(kenon_core::sound_add::add_cry(&bridge, "Voltwing", &sine(0.5, 22050)).is_err());
    assert!(kenon_core::sound_add::add_cry(&bridge, "Long", &sine(20.0, 22050)).is_err());
}

#[test]
fn an_added_pokemon_reverts_to_its_source() {
    use kenon_core::species_add::{add, add_form};
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let project = bridge.project().unwrap();
    let first = add(&bridge, 26, "Raichu-A", None).unwrap();
    let form = first + 1;
    add_form(&bridge, first, 25, None).unwrap();
    // A second one comes after the form, which keeps its slot; one made from
    // the mod's own goes back to the game's.
    let second = add(&bridge, first, "Raichu-B", None).unwrap();
    assert_eq!(second, form + 1);
    for (slot, from) in [(first, 26), (second, 26), (form, 25)] {
        for (arc, index, game) in [
            (7, 7 + 2 * slot, 7 + 2 * from),
            (4, 20 * slot, 20 * from),
            (18, slot, from),
        ] {
            let (m, game) = (Member { arc, index }, Member { arc, index: game });
            project.write_member(arc, index, b"drawn over").unwrap();
            catalog::revert(&bridge, m).unwrap();
            assert_eq!(
                bridge.member(m).unwrap(),
                bridge.game_member(game).unwrap(),
                "{arc} {slot}"
            );
        }
    }
    // Its stats too, and it keeps its form.
    let stats = Member {
        arc: 16,
        index: first,
    };
    let mut mine = bridge.member(stats).unwrap();
    let before = mine.clone();
    mine[0] ^= 1;
    project.write_member(16, first, &mine).unwrap();
    catalog::revert(&bridge, stats).unwrap();
    assert_eq!(bridge.member(stats).unwrap(), before);
    // A game Pokemon's icon goes back to the game's.
    let game = Member { arc: 7, index: 59 };
    project.write_member(7, 59, b"drawn over").unwrap();
    catalog::revert(&bridge, game).unwrap();
    assert_eq!(
        bridge.member(game).unwrap(),
        bridge.game_member(game).unwrap()
    );
}
