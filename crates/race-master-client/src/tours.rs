//! What leads from one track to the next: the tours of the series, the track of the day, and runs
//! that others sent as a challenge. There is no server: the first follows from the player's times,
//! the second from the date, and a challenge carries its run with it.

use crate::store::{self, Kept};
use race_master_sim::generate::TrackId;
use race_master_sim::replay::clock;
use race_master_sim::series::{SERIES, TOURS};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// How far the player is on a tour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    /// A medal on every track of the one before opens it.
    pub open: bool,
    /// So many of its tracks have a medal.
    pub medals: usize,
    /// All of its tracks together, once each has a time.
    pub total: Option<u32>,
    /// The medal that total is worth.
    pub medal: usize,
}

impl Standing {
    /// Every track of the tour of this number has a medal.
    pub fn done(&self, tour: usize) -> bool {
        self.medals == TOURS[tour].tracks.len()
    }

    /// Where it stands and what is next, in a few words.
    pub fn line(&self, tour: usize) -> String {
        if !self.open {
            let before = &TOURS[tour - 1];
            return format!(
                "Opens with {} medals in {}",
                before.tracks.len(),
                before.name
            );
        }
        if let Some(total) = self.total.filter(|_| self.done(tour)) {
            let next = TOURS[tour].times();
            return match next.get(self.medal) {
                Some(&next) => {
                    let name = crate::hud::MEDAL_NAMES[self.medal + 1].to_lowercase();
                    format!("{} in all, {name} in {}", clock(total), clock(next))
                }
                None => format!("{} in all", clock(total)),
            };
        }
        let of = TOURS[tour].tracks.len();
        match TOURS.get(tour + 1) {
            Some(next) => format!("{} of {of} medals, then {}", self.medals, next.name),
            None => format!("{} of {of} medals", self.medals),
        }
    }
}

/// The medal a time is worth against bronze, silver, gold and the pilot.
pub fn medal(times: [u32; 4], ticks: u32) -> usize {
    times.iter().filter(|&&time| ticks <= time).count()
}

/// The player's time on a track and the next one to beat.
pub fn goal(times: [u32; 4], best: Option<u32>) -> String {
    let have = best.map_or(0, |best| medal(times, best));
    let next = times.get(have).map(|&time| {
        let name = crate::hud::MEDAL_NAMES[have + 1].to_lowercase();
        format!("{name} in {}", clock(time))
    });
    let best = best.map(clock);
    best.into_iter().chain(next).collect::<Vec<_>>().join(", ")
}

/// Every tour, from the player's best time on each track of the series.
pub fn standings(best: &[Option<u32>]) -> [Standing; TOURS.len()] {
    let mut open = true;
    std::array::from_fn(|at| {
        let tour = &TOURS[at];
        let best = &best[tour.tracks.clone()];
        let entries = &SERIES[tour.tracks.clone()];
        let medals = best.iter().zip(entries);
        let medals = medals.filter(|(best, entry)| best.is_some_and(|t| medal(entry.times, t) > 0));
        let total: Option<u32> = best.iter().copied().sum();
        let standing = Standing {
            open,
            medals: medals.count(),
            total,
            medal: total.map_or(0, |total| medal(tour.times(), total)),
        };
        open = standing.done(at);
        standing
    })
}

/// The track to go on with: the first without a medal, or the first of all.
pub fn first_left(best: &[Option<u32>]) -> usize {
    let left = |(best, entry): (&Option<u32>, _)| {
        let entry: &race_master_sim::series::Entry = entry;
        best.is_none_or(|time| medal(entry.times, time) == 0)
    };
    best.iter().zip(SERIES.iter()).position(left).unwrap_or(0)
}

/// Days since 1970, the same for everybody at the same moment.
pub fn today() -> u32 {
    let now = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH);
    u32::try_from(now.unwrap_or_default().as_secs() / 86_400).unwrap_or(0)
}

/// The track of a day. The week blows up from a calm Monday to a storm on Saturday and Sunday.
pub fn of_day(day: u32) -> TrackId {
    const LEVEL: [u8; 7] = [0, 1, 2, 2, 3, 4, 4];
    // The first day was a Thursday.
    let level = LEVEL[(day as usize + 3) % 7];
    // Far from the small seeds that people type.
    let seed = day.wrapping_mul(2_654_435_761);
    TrackId { seed, level }
}

/// Year, month and day of the month (after Howard Hinnant's `civil_from_days`).
fn civil(day: u32) -> (u32, u32, u32) {
    let z = day + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u32::from(month <= 2);
    (year, month, doy - (153 * mp + 2) / 5 + 1)
}

/// `2026-12-27`.
pub fn date(day: u32) -> String {
    let (year, month, day) = civil(day);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `27 December`.
pub fn spoken(day: u32) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let (_, month, day) = civil(day);
    format!("{day} {}", MONTHS[month as usize - 1])
}

/// Reads what [`date`] writes, or `today`.
pub fn read_day(text: &str) -> Option<u32> {
    if text == "today" {
        return Some(today());
    }
    let mut parts = text.splitn(3, '-').map(|part| part.parse::<u32>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1970..10_000).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = if month <= 2 { year - 1 } else { year };
    let (era, yoe) = (year / 400, year % 400);
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + (153 * mp + 2) / 5 + day - 1;
    let found = (era * 146_097 + doe).checked_sub(719_468)?;
    // There is no 31st of June.
    (civil(found) == (if month <= 2 { year + 1 } else { year }, month, day)).then_some(found)
}

/// So many days and challenges are remembered.
const MOST: usize = 400;

/// What came of the days and the challenges, kept beside the best times.
#[derive(Default)]
pub struct Log {
    /// Best time and medal on the track of a day.
    days: BTreeMap<u32, (u32, usize)>,
    /// Which challenges were driven, and whether they are won; the oldest first.
    duels: Vec<(String, bool)>,
    kept: bool,
}

/// What a challenge is known by: its track and the time to beat.
fn duel(track: u64, time: u32) -> String {
    format!("{track:016x}-{time}")
}

impl Log {
    /// `kept` says whether it is read and written, like the records.
    pub fn open(kept: bool) -> Self {
        let text = kept.then(|| store::read(Kept::Log)).flatten();
        Self {
            kept,
            ..text.map(|text| Self::read(&text)).unwrap_or_default()
        }
    }

    pub fn day(&self, day: u32) -> Option<(u32, usize)> {
        self.days.get(&day).copied()
    }

    /// On how many days there was a medal.
    pub fn days(&self) -> usize {
        self.days.values().filter(|(_, medal)| *medal > 0).count()
    }

    pub fn drove(&mut self, day: u32, time: u32, medal: usize) {
        if self.days.insert(day, (time, medal)) == Some((time, medal)) {
            return;
        }
        while self.days.len() > MOST {
            self.days.pop_first();
        }
        self.write();
    }

    /// How many challenges are won, and how many were driven.
    pub fn duels(&self) -> (usize, usize) {
        let won = self.duels.iter().filter(|(_, won)| *won).count();
        (won, self.duels.len())
    }

    pub fn won(&self, track: u64, time: u32) -> bool {
        self.duels.contains(&(duel(track, time), true))
    }

    /// A challenge was driven. One that is won stays won.
    pub fn fought(&mut self, track: u64, time: u32, won: bool) {
        let key = duel(track, time);
        match self.duels.iter_mut().find(|(known, _)| *known == key) {
            Some((_, before)) if *before || !won => return,
            Some((_, before)) => *before = true,
            None => self.duels.push((key, won)),
        }
        if self.duels.len() > MOST {
            self.duels.remove(0);
        }
        self.write();
    }

    fn text(&self) -> String {
        let days = self.days.iter();
        let days: Map<String, Value> = days
            .map(|(&day, &(time, medal))| (date(day), json!([time, medal])))
            .collect();
        json!({ "days": days, "duels": self.duels }).to_string()
    }

    fn read(text: &str) -> Self {
        let value: Value = serde_json::from_str(text).unwrap_or_default();
        let day = |(day, value): (&String, &Value)| {
            let time = u32::try_from(value[0].as_u64()?).ok()?;
            let medal = usize::try_from(value[1].as_u64()?).ok()?.min(4);
            Some((read_day(day)?, (time, medal)))
        };
        let duel = |value: &Value| Some((value[0].as_str()?.to_owned(), value[1].as_bool()?));
        let days = value["days"].as_object().into_iter().flatten();
        let duels = value["duels"].as_array().into_iter().flatten();
        Self {
            days: days.filter_map(day).collect(),
            duels: duels.filter_map(duel).collect(),
            kept: false,
        }
    }

    fn write(&self) {
        if self.kept
            && let Err(error) = store::write(Kept::Log, &self.text())
        {
            crate::log(&format!("days and challenges: {error}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every track of the first `count` at the medal's time.
    fn best(count: usize, medal: usize) -> Vec<Option<u32>> {
        let times = SERIES.iter().map(|entry| entry.times[medal - 1]);
        let times = times.enumerate();
        times.map(|(i, time)| (i < count).then_some(time)).collect()
    }

    #[test]
    fn a_medal_on_every_track_opens_the_next_tour() {
        let open = |count, medal| standings(&best(count, medal)).map(|standing| standing.open);
        assert_eq!(open(0, 1), [true, false, false]);
        assert_eq!(open(2, 3), [true, false, false]);
        assert_eq!(open(3, 1), [true, true, false]);
        assert_eq!(open(10, 1), [true, true, true]);
        // A time that is no medal opens nothing.
        let mut slow = best(3, 1);
        slow[1] = slow[1].map(|time| time + 1);
        assert!(!standings(&slow)[1].open);
        assert_eq!(first_left(&slow), 1);
        assert_eq!((first_left(&best(3, 1)), first_left(&best(10, 1))), (3, 0));
    }

    #[test]
    fn a_tours_total_makes_up_for_a_weak_track_with_a_strong_one() {
        let mut best = best(3, 2);
        assert_eq!(standings(&best)[0].medal, 2);
        let bronze = SERIES[0].times[0];
        let lost = bronze - best[0].unwrap();
        best[0] = Some(bronze);
        assert_eq!(standings(&best)[0].medal, 1);
        best[1] = best[1].map(|time| time - lost);
        assert_eq!(standings(&best)[0].medal, 2);
        assert!(standings(&best)[0].line(0).contains("gold in"));
        assert_eq!(standings(&best)[1].line(1), "0 of 3 medals, then Open Sea");
        assert_eq!(
            standings(&best)[2].line(2),
            "Opens with 3 medals in Breakwaters"
        );
    }

    #[test]
    fn a_day_has_its_date_and_its_level() {
        assert_eq!(
            (date(0), date(20_814)),
            ("1970-01-01".into(), "2026-12-27".into())
        );
        assert_eq!(spoken(20_814), "27 December");
        for day in (0..40_000).chain([800_000]) {
            assert_eq!(read_day(&date(day)), Some(day));
        }
        for wrong in [
            "2026-02-29",
            "2026-13-01",
            "2026-06-31",
            "2026",
            "x-y-z",
            "1969-12-31",
        ] {
            assert_eq!(read_day(wrong), None, "{wrong}");
        }
        // 2026-12-27 is a Sunday, and the day after a calm Monday.
        let levels = [20_813, 20_814, 20_815, 20_816].map(|day| of_day(day).level);
        assert_eq!(levels, [4, 4, 0, 1]);
        assert_ne!(of_day(20_814).seed, of_day(20_815).seed);
    }

    #[test]
    fn a_challenge_that_is_won_stays_won() {
        let mut log = Log::default();
        log.fought(7, 3000, false);
        assert_eq!((log.duels(), log.won(7, 3000)), ((0, 1), false));
        log.fought(7, 3000, true);
        log.fought(7, 3000, false);
        log.fought(7, 2900, false);
        assert_eq!((log.duels(), log.won(7, 3000)), ((1, 2), true));
        log.drove(20_814, 4000, 2);
        log.drove(20_815, 5000, 0);
        let again = Log::read(&log.text());
        assert_eq!((again.duels(), again.days()), ((1, 2), 1));
        assert_eq!(again.day(20_814), Some((4000, 2)));
        assert!(Log::read("nonsense").days.is_empty());
    }
}
