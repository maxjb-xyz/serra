//! Works out which app each of Serra's APO instances is carrying.
//!
//! Windows tells an APO nothing about the process behind its stream, but it does give Serra a
//! peak meter for every app's audio session. Both meters see the same audio, so their loudness
//! over time moves together. The matcher samples both sides at the same instants (~20 Hz),
//! keeps a few seconds of history, and pairs each instance with the session whose envelope it
//! tracks best. The audio itself never leaves audiodg; only peak levels are compared.
//!
//! Matching is sticky: once paired, an instance keeps its session unless a different session
//! clearly fits better for a sustained period, so a quiet moment or a shared sound effect can't
//! flip a game's EQ onto Discord.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

/// Observations kept per meter (~3 s at 20 Hz).
const HISTORY: usize = 64;
/// Minimum non-silent observations before a pair is judged.
const MIN_ACTIVE: usize = 12;
/// Correlation needed to make a first match.
const MATCH_THRESHOLD: f32 = 0.6;
/// How far ahead of the runner-up the best session must be.
const MARGIN: f32 = 0.25;
/// A rematch needs the challenger to beat the current session by this much...
const SWITCH_MARGIN: f32 = 0.25;
/// ...for this many consecutive evaluations.
const SWITCH_PERSISTENCE: u32 = 20;
/// Peaks below this (−60 dBFS) count as silence.
const SILENCE: f32 = 0.001;

/// A meter reading in dB, floored at the silence threshold, which keeps the correlation about
/// loudness *shape* rather than being dominated by a few loud peaks.
fn to_db(peak: f32) -> f32 {
    20.0 * peak.max(SILENCE).log10()
}

#[derive(Debug, Default)]
struct Series {
    values: VecDeque<f32>,
}

impl Series {
    fn push(&mut self, peak: f32) {
        if self.values.len() == HISTORY {
            self.values.pop_front();
        }
        self.values.push_back(to_db(peak));
    }
}

/// Pearson correlation of an instance series `a` with a session series `b` over their
/// overlapping tail, considering only moments when the instance was audible (a session that is
/// silent then can't be its source, which the correlation reflects). Returns `None` without
/// enough evidence about the instance.
fn correlation(a: &Series, b: &Series) -> Option<f32> {
    let n = a.values.len().min(b.values.len());
    let silent = to_db(0.0);
    let pairs: Vec<(f32, f32)> = a
        .values
        .iter()
        .skip(a.values.len() - n)
        .zip(b.values.iter().skip(b.values.len() - n))
        .map(|(x, y)| (*x, *y))
        .filter(|(x, _)| *x > silent + 0.5)
        .collect();
    if pairs.len() < MIN_ACTIVE {
        return None;
    }
    let len = pairs.len() as f32;
    let (mean_x, mean_y) = pairs
        .iter()
        .fold((0.0, 0.0), |(sx, sy), (x, y)| (sx + x / len, sy + y / len));
    let (mut cov, mut var_x, mut var_y) = (0.0_f32, 0.0_f32, 0.0_f32);
    for (x, y) in &pairs {
        cov += (x - mean_x) * (y - mean_y);
        var_x += (x - mean_x).powi(2);
        var_y += (y - mean_y).powi(2);
    }
    if var_x < 1e-3 {
        // A flat instance envelope (a constant tone) can't be told apart from anything.
        return None;
    }
    if var_y < 1e-3 {
        // The session stayed flat (usually silent) while the instance moved: not its source.
        return Some(0.0);
    }
    Some(cov / (var_x * var_y).sqrt())
}

#[derive(Debug)]
struct Pairing<S> {
    session: S,
    challenger: Option<(S, u32)>,
}

/// Matches APO instances (keyed by `I`) to audio sessions (keyed by `S`).
#[derive(Debug)]
pub struct StreamMatcher<I, S> {
    instances: HashMap<I, Series>,
    sessions: HashMap<S, Series>,
    pairings: HashMap<I, Pairing<S>>,
}

impl<I, S> Default for StreamMatcher<I, S> {
    fn default() -> Self {
        Self {
            instances: HashMap::new(),
            sessions: HashMap::new(),
            pairings: HashMap::new(),
        }
    }
}

impl<I: Copy + Eq + Hash, S: Clone + Eq + Hash> StreamMatcher<I, S> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one simultaneous reading of every live instance and session, drops ones that
    /// disappeared, and re-evaluates pairings.
    ///
    /// `same_endpoint(instance, session)` lets the caller rule out pairs on different devices.
    pub fn observe(
        &mut self,
        instances: &[(I, f32)],
        sessions: &[(S, f32)],
        same_endpoint: impl Fn(&I, &S) -> bool,
    ) {
        self.instances
            .retain(|id, _| instances.iter().any(|(live, _)| live == id));
        self.sessions
            .retain(|key, _| sessions.iter().any(|(live, _)| live == key));
        self.pairings.retain(|id, pairing| {
            self.instances.contains_key(id) && self.sessions.contains_key(&pairing.session)
        });
        for (id, peak) in instances {
            self.instances.entry(*id).or_default().push(*peak);
        }
        for (key, peak) in sessions {
            self.sessions.entry(key.clone()).or_default().push(*peak);
        }

        for (id, _) in instances {
            let series = &self.instances[id];
            let mut scored: Vec<(S, f32)> = self
                .sessions
                .iter()
                .filter(|(key, _)| same_endpoint(id, key))
                .filter_map(|(key, other)| Some((key.clone(), correlation(series, other)?)))
                .collect();
            scored.sort_by(|a, b| b.1.total_cmp(&a.1));
            let Some((best, best_score)) = scored.first().cloned() else {
                continue;
            };
            let runner_up = scored.get(1).map_or(-1.0, |(_, score)| *score);

            match self.pairings.get_mut(id) {
                None => {
                    if best_score >= MATCH_THRESHOLD && best_score - runner_up >= MARGIN {
                        self.pairings.insert(
                            *id,
                            Pairing {
                                session: best,
                                challenger: None,
                            },
                        );
                    }
                }
                Some(pairing) if pairing.session == best => pairing.challenger = None,
                Some(pairing) => {
                    let current = scored
                        .iter()
                        .find(|(key, _)| *key == pairing.session)
                        .map_or(-1.0, |(_, score)| *score);
                    if best_score >= MATCH_THRESHOLD && best_score - current >= SWITCH_MARGIN {
                        let count = match &pairing.challenger {
                            Some((challenger, count)) if *challenger == best => count + 1,
                            _ => 1,
                        };
                        if count >= SWITCH_PERSISTENCE {
                            pairing.session = best;
                            pairing.challenger = None;
                        } else {
                            pairing.challenger = Some((best, count));
                        }
                    } else {
                        pairing.challenger = None;
                    }
                }
            }
        }
    }

    /// The session an instance is currently matched to, if any.
    pub fn session_for(&self, instance: &I) -> Option<&S> {
        self.pairings.get(instance).map(|pairing| &pairing.session)
    }

    /// All current pairings.
    pub fn pairings(&self) -> impl Iterator<Item = (&I, &S)> {
        self.pairings
            .iter()
            .map(|(id, pairing)| (id, &pairing.session))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic "game-like" and "voice-like" envelopes.
    fn game(t: usize) -> f32 {
        0.3 + 0.25 * ((t as f32 * 0.37).sin() * (t as f32 * 0.11).cos()).abs()
    }
    fn voice(t: usize) -> f32 {
        // Bursts of speech with silent gaps.
        if (t / 7).is_multiple_of(3) {
            0.0
        } else {
            0.1 + 0.2 * ((t as f32 * 1.3).sin()).abs()
        }
    }
    fn music(t: usize) -> f32 {
        0.2 + 0.1 * ((t as f32 * 0.05).sin())
    }

    fn any(_: &u64, _: &&str) -> bool {
        true
    }

    #[test]
    fn instances_match_the_session_they_carry() {
        let mut matcher = StreamMatcher::<u64, &str>::new();
        for t in 0..40 {
            // Instance meters are pre-volume and slightly time-smeared; session meters are not.
            let instances = [(1, game(t) * 1.8), (2, voice(t) * 0.9), (3, music(t) * 1.1)];
            let sessions = [
                ("game.exe", game(t)),
                ("discord.exe", voice(t)),
                ("spotify.exe", music(t)),
            ];
            matcher.observe(&instances, &sessions, any);
        }
        assert_eq!(matcher.session_for(&1), Some(&"game.exe"));
        assert_eq!(matcher.session_for(&2), Some(&"discord.exe"));
        assert_eq!(matcher.session_for(&3), Some(&"spotify.exe"));
    }

    #[test]
    fn noisy_meters_still_match() {
        // Meter windows don't line up exactly between audiodg and the session API: add up to
        // ±30% multiplicative jitter on every session reading.
        let mut seed = 0x2545_f491_u32;
        let mut jitter = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            0.7 + 0.6 * (seed as f32 / u32::MAX as f32)
        };
        let mut matcher = StreamMatcher::<u64, &str>::new();
        for t in 0..60 {
            let instances = [(1, game(t)), (2, voice(t))];
            let sessions = [("game", game(t) * jitter()), ("chat", voice(t) * jitter())];
            matcher.observe(&instances, &sessions, any);
        }
        assert_eq!(matcher.session_for(&1), Some(&"game"));
        assert_eq!(matcher.session_for(&2), Some(&"chat"));
    }

    #[test]
    fn silence_alone_never_produces_a_match() {
        let mut matcher = StreamMatcher::<u64, &str>::new();
        for _ in 0..80 {
            matcher.observe(&[(1, 0.0)], &[("a", 0.0), ("b", 0.0)], any);
        }
        assert_eq!(matcher.session_for(&1), None);
    }

    #[test]
    fn ambiguous_sessions_are_left_unmatched() {
        // Two apps playing the exact same audio can't be told apart; better none than wrong.
        let mut matcher = StreamMatcher::<u64, &str>::new();
        for t in 0..60 {
            matcher.observe(&[(1, game(t))], &[("a", game(t)), ("b", game(t))], any);
        }
        assert_eq!(matcher.session_for(&1), None);
    }

    #[test]
    fn a_brief_coincidence_does_not_steal_a_match() {
        let mut matcher = StreamMatcher::<u64, &str>::new();
        for t in 0..40 {
            matcher.observe(
                &[(1, game(t))],
                &[("game", game(t)), ("chat", voice(t))],
                any,
            );
        }
        assert_eq!(matcher.session_for(&1), Some(&"game"));
        // For a few ticks the game goes quiet and the instance tracks chat.
        for t in 40..48 {
            matcher.observe(&[(1, voice(t))], &[("game", 0.0), ("chat", voice(t))], any);
        }
        assert_eq!(matcher.session_for(&1), Some(&"game"));
    }

    #[test]
    fn endpoint_filter_and_cleanup() {
        let mut matcher = StreamMatcher::<u64, &str>::new();
        for t in 0..40 {
            matcher.observe(&[(1, game(t))], &[("game", game(t))], |_, _| false);
        }
        assert_eq!(matcher.session_for(&1), None);
        for t in 0..40 {
            matcher.observe(&[(1, game(t))], &[("game", game(t))], any);
        }
        assert_eq!(matcher.session_for(&1), Some(&"game"));
        matcher.observe(&[], &[("game", 0.5)], any);
        assert_eq!(matcher.pairings().count(), 0);
    }
}
