//! Far terrain on any lap: the level keeps each chunk once, at 0 <= X < circumference, and far
//! terrain is asked for wherever a player looks. Requests go to the stored chunk and the answers back
//! to every place that asked.

use std::collections::HashMap;

/// The most stored chunks remembered: each request replaces the last, so what one left out is never
/// answered.
const ASKED: usize = 8192;

/// X (blocks or chunks) on the stored lap of a ring `around` long.
pub fn stored(x: i32, around: i32) -> i32 {
    x.rem_euclid(around)
}

#[derive(Default)]
pub struct Laps {
    asked: HashMap<(i32, i32), Vec<(i32, i32)>>,
    centre: i32,
}

impl Laps {
    /// `chunks` asked for around chunk X `centre`: the stored chunks to read, each once, in order.
    pub fn ask(&mut self, chunks: &[(i32, i32)], centre: i32, around: i32) -> Vec<(i32, i32)> {
        self.centre = centre;
        if self.asked.len() > ASKED {
            self.asked.clear();
        }
        let mut read = Vec::with_capacity(chunks.len());
        for &(x, z) in chunks {
            let key = (stored(x, around), z);
            let asked = self.asked.entry(key).or_default();
            if !asked.contains(&(x, z)) {
                asked.push((x, z));
            }
            read.push(key);
        }
        let mut seen = std::collections::HashSet::new();
        read.retain(|key| seen.insert(*key));
        read
    }

    /// Where an answer for chunk `key` goes: every place that asked, and its copy nearest the last
    /// centre (a batch also brings neighbours nobody asked for).
    pub fn answer(&mut self, key: (i32, i32), around: i32) -> Vec<(i32, i32)> {
        let x = stored(key.0, around);
        let mut places = self.asked.remove(&(x, key.1)).unwrap_or_default();
        let laps = (self.centre - x + around / 2).div_euclid(around);
        let nearest = (x + laps * around, key.1);
        if !places.contains(&nearest) {
            places.push(nearest);
        }
        places
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_on_another_lap_reads_the_stored_chunk_and_is_answered_there() {
        let mut laps = Laps::default();
        // Lap 2 of a ring of 1024 chunks, looking back over the seam.
        let read = laps.ask(&[(1054, 13), (1023, 0), (1054, 13)], 1060, 1024);
        assert_eq!(read, [(30, 13), (1023, 0)]);
        assert_eq!(laps.answer((30, 13), 1024), [(1054, 13)]);
        assert_eq!(laps.answer((1023, 0), 1024), [(1023, 0)]);
        // A neighbour nobody asked for goes to the copy nearest the player.
        assert_eq!(laps.answer((31, 13), 1024), [(1055, 13)]);
        assert_eq!(laps.answer((1022, 1), 1024), [(1022, 1)]);
    }

    #[test]
    fn west_of_the_seam_and_both_ends_of_a_chunk_seen_twice() {
        let mut laps = Laps::default();
        assert_eq!(laps.ask(&[(-2, 3), (62, 3)], -3, 64), [(62, 3)]);
        assert_eq!(laps.answer((62, 3), 64), [(-2, 3), (62, 3)]);
        assert_eq!(stored(-1, 64), 63);
    }
}
