//! A track on its way to somebody else: as a link that carries everything itself, for there is no
//! server, or as a file. Both carry the name, the track and the builder's best run, which is the
//! proof that it can be driven and the ghost to beat.
//!
//! A link is the page's address with `#code=…&name=…&run=…` behind it, and `&beat=1` if it is a challenge
//! to be faster than that run. What stands behind `#` never
//! reaches a server and may be long; the program that passes the link on may still cut it.

use crate::records::{hex, unhex};
use crate::shelf::tidy;
use race_master_sim::replay::Recording;
use race_master_sim::track::{Track, Unread};
use serde_json::{Value, json};

/// Where the game is played in a browser.
pub const PAGE: &str = "https://moenarch-games.github.io/race-master/";
/// No link is made longer than this: browsers take more, but not everything that passes one on.
pub const LONGEST: usize = 8_000;
/// A file that is larger is not even read.
const LARGEST: usize = 2_000_000;

/// A track as it was sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Parcel {
    pub name: String,
    pub track: Track,
    /// Not driven again yet: it may be from another version, or false.
    pub run: Option<Recording>,
    /// It carried a run that cannot be read.
    pub damaged: bool,
    /// It is a challenge: the run is there to be beaten.
    pub beat: bool,
}

/// A link, and whether the run is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub address: String,
    pub run: bool,
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn letters(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 4 / 3 + 3);
    for three in bytes.chunks(3) {
        let byte = |i: usize| u32::from(three.get(i).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for i in 0..=three.len() {
            text.push(char::from(LETTERS[(bits >> (18 - 6 * i)) as usize & 63]));
        }
    }
    text
}

fn bytes_of(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    for four in text.as_bytes().chunks(4) {
        let mut bits = 0;
        for i in 0..4 {
            let letter = four.get(i).copied().unwrap_or(b'A');
            bits = bits << 6 | LETTERS.iter().position(|&l| l == letter)? as u32;
        }
        let whole = bits.to_be_bytes();
        bytes.extend(&whole[1..four.len().max(1)]);
    }
    Some(bytes)
}

fn escaped(name: &str) -> String {
    use std::fmt::Write;
    name.bytes().fold(String::new(), |mut text, byte| {
        if byte.is_ascii_alphanumeric() {
            text.push(char::from(byte));
        } else {
            let _ = write!(text, "%{byte:02X}");
        }
        text
    })
}

fn unescaped(text: &str) -> String {
    let (mut bytes, mut from) = (Vec::new(), text.as_bytes());
    while let Some((&first, rest)) = from.split_first() {
        from = rest;
        let pair = rest.get(..2).filter(|_| first == b'%');
        let byte =
            pair.and_then(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok());
        if byte.is_some() {
            from = &rest[2..];
        }
        bytes.push(byte.unwrap_or(if first == b'+' { b' ' } else { first }));
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The link to a track on `page`, or to a challenge to `beat` the run. A run that makes it too long
/// stays out.
pub fn link(page: &str, name: &str, track: &Track, run: Option<&Recording>, beat: bool) -> Link {
    let beat = if beat { "&beat=1" } else { "" };
    let address = format!("{page}#code={}&name={}", track.to_text(), escaped(name));
    let whole = run.map(|run| format!("{address}{beat}&run={}", letters(&run.to_bytes())));
    match whole.filter(|whole| whole.len() <= LONGEST) {
        Some(address) => Link { address, run: true },
        None => Link {
            address,
            run: false,
        },
    }
}

/// The value of a name in `code=…&name=…`.
pub fn value(text: &str, name: &str) -> Option<String> {
    let fields = text.split(['#', '?', '&']);
    let mut named = fields.filter_map(|field| field.split_once('='));
    let (_, value) = named.find(|(key, _)| *key == name)?;
    Some(unescaped(value))
}

/// The contents of a file.
pub fn file(name: &str, track: &Track, run: Option<&Recording>, beat: bool) -> String {
    let value = json!({
        "race-master": "track",
        "version": 1,
        "name": name,
        "text": track.to_text(),
        "run": run.map(|run| hex(&run.to_bytes())),
        "beat": beat,
    });
    format!("{value:#}\n")
}

/// What a file is called.
pub fn file_name(name: &str) -> String {
    let safe = |c: char| if c.is_alphanumeric() { c } else { '-' };
    let name: String = name.to_lowercase().chars().map(safe).collect();
    format!("{}.track.json", name.trim_matches('-'))
}

fn parcel(name: &str, text: &str, run: Option<Vec<u8>>, beat: bool) -> Result<Parcel, Unread> {
    let sent = run.is_some();
    let run = run.and_then(|run| Recording::from_bytes(&run).ok());
    Ok(Parcel {
        name: tidy(name),
        track: Track::from_text(text)?,
        damaged: sent && run.is_none(),
        beat: beat && run.is_some(),
        run,
    })
}

/// Reads a track from whatever somebody has of it: a link, its end, the text alone, or a file.
///
/// # Errors
///
/// Why there is no track in it.
pub fn read(text: &str) -> Result<Parcel, Unread> {
    let text = text.trim();
    if text.len() > LARGEST {
        return Err(Unread::TooLarge);
    }
    if text.starts_with('{') {
        let value: Value = serde_json::from_str(text).map_err(|_| Unread::Damaged)?;
        if value["race-master"] != "track" {
            return Err(Unread::NotATrack);
        }
        if value["version"].as_u64().is_none_or(|version| version > 1) {
            return Err(Unread::Newer);
        }
        let name = value["name"].as_str().unwrap_or_default();
        let code = value["text"].as_str().ok_or(Unread::Damaged)?;
        let run = value["run"].as_str();
        let run = run.map(|run| unhex(run).unwrap_or_default());
        return parcel(name, code, run, value["beat"] == true);
    }
    if let Some(code) = value(text, "code") {
        let name = value(text, "name").unwrap_or_default();
        let run = value(text, "run").map(|run| bytes_of(&run).unwrap_or_default());
        let beat = value(text, "beat").is_some();
        return parcel(&name, &code, run, beat);
    }
    parcel("", text, None, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use race_master_sim::car::Controls;
    use race_master_sim::track::Builder;

    fn run(track: &Track, ticks: u32) -> Recording {
        // Somebody at the wheel for all of it.
        let steer = |i: u32| (i * 7 % 200) as f32 / 100.0 - 1.0;
        Recording {
            track: track.fingerprint(),
            controls: (0..ticks)
                .map(|i| Controls::new(steer(i), 1.0, 0.0))
                .collect(),
            time: ticks,
            splits: vec![ticks / 2],
        }
    }

    #[test]
    fn a_track_arrives_as_it_was_sent() {
        let track = Builder::new(6)
            .with("start")
            .with("loop-r")
            .with("finish")
            .track;
        let name = "Loop & Söhne, 100 %";
        let run = run(&track, 200);
        let sent = link(PAGE, name, &track, Some(&run), false);
        assert!(sent.run && sent.address.is_ascii(), "{sent:?}");
        let whole = Parcel {
            name: name.to_owned(),
            track: track.clone(),
            run: Some(run.clone()),
            damaged: false,
            beat: false,
        };
        assert_eq!(read(&sent.address).as_ref(), Ok(&whole));
        let end = sent.address.split_once('#').unwrap().1;
        assert_eq!(read(end).as_ref(), Ok(&whole));
        let sent = file(name, &track, Some(&run), false);
        assert_eq!(read(&sent).as_ref(), Ok(&whole));
        let challenge = Parcel {
            beat: true,
            ..whole
        };
        let sent = link(PAGE, name, &track, Some(&run), true);
        assert_eq!(read(&sent.address).as_ref(), Ok(&challenge));
        let sent = file(name, &track, Some(&run), true);
        assert_eq!(read(&sent).as_ref(), Ok(&challenge));
        assert_eq!(read(&track.to_text()).unwrap().track, track);
        assert_eq!(file_name(name), "loop---söhne--100.track.json");
    }

    #[test]
    fn a_long_run_stays_out_of_the_link() {
        let track = Builder::new(6).with("start").with("finish").track;
        let sent = link(PAGE, "Long", &track, Some(&run(&track, 20_000)), true);
        assert!(!sent.run && sent.address.len() < 200);
        let parcel = read(&sent.address).unwrap();
        // Without the run there is nothing to beat.
        assert!(parcel.run.is_none() && !parcel.beat);
    }

    #[test]
    fn what_is_no_track_is_refused_with_the_reason() {
        let track = Builder::new(6).with("start").with("finish").track;
        let text = track.to_text();
        let wrong = format!("{}0{}", &text[..4], &text[5..]);
        let later = json!({ "race-master": "track", "version": 2 }).to_string();
        for (sent, why) in [
            ("https://example.org/", Unread::NotATrack),
            ("{\"a\": 1}", Unread::NotATrack),
            ("{", Unread::Damaged),
            (&later, Unread::Newer),
            (&format!("{PAGE}#code={wrong}"), Unread::Damaged),
            (&"x".repeat(LARGEST + 1), Unread::TooLarge),
        ] {
            assert_eq!(read(sent), Err(why));
        }
        // The track counts even when its run does not.
        let cut = read(&format!("{PAGE}#code={text}&run=AAAA")).unwrap();
        assert!(cut.damaged && cut.run.is_none() && cut.track == track);
    }

    #[test]
    fn bytes_become_letters_and_bytes_again() {
        for length in 0..10u8 {
            let bytes: Vec<u8> = (0..length).map(|i| i.wrapping_mul(91)).collect();
            assert_eq!(bytes_of(&letters(&bytes)), Some(bytes));
        }
        assert_eq!(bytes_of("a b"), None);
    }
}
