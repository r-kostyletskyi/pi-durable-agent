//! The native half of `web.tsx` and `web/finished.ts`: a chime when a top-level session stops working, and a
//! toast that opens it when it is not the one on screen. Subagents give neither. A session works while its own
//! run or any session below it does, and the signal comes only once it has stayed idle for a moment.

use std::collections::{HashMap, HashSet};

use pi_durable_agent_native_sdk::rune::{AudioClip, AudioClipPlayer, Tx};
use pi_durable_agent_native_sdk::{Half, Host, SessionRow};

/// A parent's report reaches it a moment after its last child idles; a run that starts again in this time did
/// not finish.
const SETTLE_S: f64 = 3.0;
const RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Row {
    id: u64,
    busy: bool,
    parent: Option<u64>,
}

impl From<&SessionRow<'_>> for Row {
    fn from(row: &SessionRow<'_>) -> Self {
        Self {
            id: row.id,
            busy: row.busy,
            parent: row.parent,
        }
    }
}

/// The sessions whose own run is busy, or any session started from it, at any depth, is: each busy row marks
/// itself and its ancestors, so a poll over a long list stays one pass.
fn working(rows: &[Row]) -> HashSet<u64> {
    let parents: HashMap<u64, Option<u64>> = rows.iter().map(|row| (row.id, row.parent)).collect();
    let mut working = HashSet::new();
    for row in rows.iter().filter(|row| row.busy) {
        let mut at = Some(row.id);
        // An id already marked has had its ancestors marked too; it also ends a list that loops.
        while let Some(id) = at.filter(|id| working.insert(*id)) {
            at = parents.get(&id).copied().flatten();
        }
    }
    working
}

/// The sessions that stopped working between two lists.
fn finished_between(before: &[Row], after: &[Row]) -> Vec<u64> {
    let (was, works) = (working(before), working(after));
    after
        .iter()
        .filter(|row| was.contains(&row.id) && !works.contains(&row.id))
        .map(|row| row.id)
        .collect()
}

#[derive(Default)]
struct Finished {
    before: Vec<Row>,
    /// The sessions that finished, and when the signal is due if they stay idle.
    due: Vec<(u64, f64)>,
    /// The chime playing; a new one takes its place.
    player: Option<AudioClipPlayer>,
}

/// Two falling notes, web's chime: each rises to 0.1 in 10 ms and falls away by 300 ms.
fn chime() -> Option<AudioClipPlayer> {
    let length = (0.43 * RATE as f64) as usize;
    let mut samples = vec![0.0_f32; length];
    for (offset, pitch) in [(0.0, 988.0), (0.12, 740.0)] {
        let start = (offset * RATE as f64) as usize;
        for (index, sample) in samples.iter_mut().enumerate().skip(start) {
            let t = (index - start) as f64 / RATE as f64;
            if t > 0.31 {
                break;
            }
            // Exponential ramps between 0.0001 and 0.1, as web's `exponentialRampToValueAtTime`.
            let volume = if t < 0.01 {
                0.0001 * 1000.0_f64.powf(t / 0.01)
            } else {
                0.1 * 0.001_f64.powf(((t - 0.01) / 0.29).min(1.0))
            };
            *sample += (volume * (std::f64::consts::TAU * pitch * t).sin()) as f32;
        }
    }
    let player = AudioClipPlayer::open(AudioClip::from_pcm_f32(RATE, 1, samples).ok()?).ok()?;
    player.play();
    Some(player)
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let now = tx.clock();
    let rows: Vec<Row> = s.sessions().iter().map(Row::from).collect();
    let held = s.store_mut().get_mut::<Finished>();
    // The list is the same on most polls (a tick, a streamed frame): nothing started or finished.
    if rows != held.before {
        // A session that works again waits its full time after the next finish.
        let works = working(&rows);
        held.due.retain(|(id, _)| !works.contains(id));
        for id in finished_between(&held.before, &rows) {
            if !held.due.iter().any(|(due, _)| *due == id) {
                held.due.push((id, now + SETTLE_S));
            }
        }
        held.before = rows;
    }
    let fired: Vec<u64> = held
        .due
        .iter()
        .filter(|(_, at)| *at <= now)
        .map(|(id, _)| *id)
        .collect();
    held.due.retain(|(_, at)| *at > now);
    if let Some(next) = held.due.iter().map(|(_, at)| *at).reduce(f64::min) {
        tx.wake_at(next);
    }
    let mut changed = false;
    for id in fired {
        let sessions = s.sessions();
        let rows: Vec<Row> = sessions.iter().map(Row::from).collect();
        let Some(ended) = sessions.iter().find(|row| row.id == id) else {
            continue;
        };
        // Subagents finish inside their parent's run; only the parent's end is worth a signal.
        if ended.parent.is_some() || working(&rows).contains(&id) {
            continue;
        }
        let title = ended.title.unwrap_or("New session").to_owned();
        let folder = ended
            .cwd
            .filter(|cwd| !cwd.is_empty())
            .map_or("no folder", |cwd| cwd.rsplit('/').next().unwrap_or(cwd))
            .to_owned();
        let elsewhere = s.session() != Some(id);
        s.store_mut().get_mut::<Finished>().player = chime();
        if elsewhere {
            s.alert_session(tx, id, title, format!("Finished · {folder}"));
            changed = true;
        }
    }
    changed
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        poll: Some(poll::<S>),
        ..Half::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u64, busy: bool, parent: Option<u64>) -> Row {
        Row { id, busy, parent }
    }

    #[test]
    fn it_names_only_a_run_that_ended() {
        let before = [
            row(1, true, None),
            row(2, true, None),
            row(3, false, None),
            row(4, true, None),
        ];
        let after = [
            row(1, false, None),
            row(2, true, None),
            row(3, false, None),
            row(4, false, None),
            row(5, false, None),
        ];
        assert_eq!(finished_between(&before, &after), [1, 4]);
        assert_eq!(finished_between(&[], &[row(1, false, None)]), [0; 0]);
    }

    #[test]
    fn a_session_works_while_a_child_or_grandchild_works() {
        let before = [
            row(1, true, None),
            row(2, false, Some(1)),
            row(3, true, Some(2)),
        ];
        let idle_parent = [
            row(1, false, None),
            row(2, false, Some(1)),
            row(3, true, Some(2)),
        ];
        let all_idle = [
            row(1, false, None),
            row(2, false, Some(1)),
            row(3, false, Some(2)),
        ];
        assert_eq!(finished_between(&before, &idle_parent), [0; 0]);
        assert_eq!(finished_between(&before, &all_idle), [1, 2, 3]);
        assert_eq!(finished_between(&idle_parent, &all_idle), [1, 2, 3]);
        let other_tree = [row(1, true, None), row(2, false, Some(1))];
        assert!(
            !working(&other_tree).contains(&2),
            "a parent working is not its child working"
        );
        assert_eq!(
            working(&[row(1, false, None), row(2, true, Some(1))]),
            HashSet::from([1, 2])
        );
    }

    #[test]
    fn a_list_that_loops_ends() {
        let rows = [row(1, false, Some(2)), row(2, false, Some(1))];
        assert!(working(&rows).is_empty());
        let rows = [row(1, true, Some(2)), row(2, false, Some(1))];
        assert_eq!(working(&rows), HashSet::from([1, 2]));
    }
}
