// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Paced SET_MESSAGE_INTERVAL work after the connect rates (ADR-043). Reduced mode: switches off what the
// autopilot streams and Kite neither requested nor reads, once the FC accepted one interval; no per-command
// ACK, an id that keeps arriving is asked again, at most MAX_ASKS times. Full mode: the rest of the reset.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Duration, Instant};

use ::mavlink::MavHeader;

/// An id counts as a stream while its last MIN_ARRIVALS arrivals lie within the window and the newest is
/// no older than it (a 0.5 Hz stream qualifies at every look).
const MIN_ARRIVALS: usize = 3;
const WINDOW: Duration = Duration::from_secs(5);
/// First look after the wanted rates went out, then this often for the whole connection.
const FIRST_EVAL: Duration = Duration::from_secs(5);
const EVAL_INTERVAL: Duration = Duration::from_secs(10);
/// One command per vehicle per gap, so a slow uplink is not flooded.
const SEND_GAP: Duration = Duration::from_millis(150);
/// An id still arriving after this many asks is left alone: the FC cannot or will not stop it.
pub(crate) const MAX_ASKS: u8 = 3;

/// Never sent a -1, consumed or not.
const PROTECTED: &[u32] = &[
    // HEARTBEAT: ArduPilot stops its heartbeat on the link.
    0,
    // Protocol traffic, not streams: parameters, COMMAND_ACK, FTP, TIMESYNC, AUTOPILOT_VERSION,
    // MESSAGE_INTERVAL, the INAV MSP tunnel.
    20, 21, 22, 23, 320, 321, 322, 323, 324, 77, 110, 111, 148, 244, 385,
    // Mission protocol (fence and rally ride on it).
    37, 38, 39, 40, 41, 43, 44, 45, 46, 47, 51, 73,
    // STATUSTEXT is a normal stream on PX4: -1 silences the FC's messages.
    253,
    // AVAILABLE_MODES and its monitor (modes.rs).
    435, 437,
];

/// The ids ArduPilot 4.5.7, 4.6.3 and 4.7.3 can switch (their mavlink id maps). Any other id is never asked:
/// 4.5 answers it with a "No ap_message for mavlink id" STATUSTEXT on all links, 4.6+ with DENIED.
const ARDUPILOT_ADDRESSABLE: &[u32] = &[
    0, 1, 2, 22, 24, 26, 27, 29, 30, 31, 32, 33, 34, 35, 36, 42, 46, 49, 62, 65, 74, 83, 85, 87, 100, 105, 108,
    116, 124, 125, 127, 128, 129, 132, 133, 136, 137, 143, 147, 148, 152, 162, 163, 164, 165, 168, 173, 178,
    180, 181, 191, 192, 193, 194, 195, 225, 226, 235, 241, 242, 245, 246, 259, 260, 262, 264, 269, 271, 277,
    280, 281, 285, 286, 295, 301, 373, 376, 435, 437, 9005, 10008, 11020, 11030, 11038, 11039,
];

/// Addressable from 4.6 only: asked from the second look on. 4.5 carries TERRAIN_REPORT in TERRAIN_REQUEST's
/// slot, so 136 also waits until 133 is neither streaming nor queued.
const ARDUPILOT_FROM_46: &[u32] = &[105, 136, 264, 269, 277, 295];
const TERRAIN_REQUEST: u32 = 133;
const TERRAIN_REPORT: u32 = 136;

fn streaming(times: &VecDeque<Instant>, now: Instant) -> bool {
    let (Some(&first), Some(&last)) = (times.front(), times.back()) else { return false };
    times.len() >= MIN_ARRIVALS && now.duration_since(last) <= WINDOW && last.duration_since(first) <= WINDOW
}

/// Whether the listener may switch `msg_id` off: neither protected nor set by the connect plan.
pub(crate) fn may_disable(msg_id: u32) -> bool {
    !PROTECTED.contains(&msg_id) && !super::streamrates::is_wanted(msg_id)
}

/// What one evaluation decided, for the log.
#[derive(Default, Debug, PartialEq)]
pub(crate) struct Evaluation {
    pub queued: Vec<u32>,
    pub gave_up: Vec<u32>,
    /// Once per listener: the FC has not accepted any SET_MESSAGE_INTERVAL, so nothing is switched off.
    pub idle: bool,
}

pub(crate) struct StreamListener {
    /// False for a full-mode reset: nothing is observed, the queue only drains.
    observe: bool,
    next_eval: Instant,
    /// An ACCEPTED SET_MESSAGE_INTERVAL was seen: INAV up to 9.x ignores COMMAND_LONG and never sets it.
    capable: bool,
    idle_reported: bool,
    /// Only ArduPilot-addressable ids are asked (`ARDUPILOT_ADDRESSABLE`).
    ardupilot: bool,
    /// ARDUPILOT_FROM_46 ids seen streaming at one look already.
    deferred: BTreeSet<u32>,
    /// The last MIN_ARRIVALS arrivals per id.
    arrivals: BTreeMap<u32, VecDeque<Instant>>,
    /// Asks so far and when the last one went out.
    asked: BTreeMap<u32, (u8, Instant)>,
    gave_up: BTreeSet<u32>,
    /// (message id, interval µs) still to send.
    queue: VecDeque<(u32, f32)>,
    last_send: Option<Instant>,
}

impl StreamListener {
    /// `now` = when the wanted rates were sent.
    pub(crate) fn new(now: Instant, ardupilot: bool) -> Self {
        Self {
            observe: true,
            ardupilot,
            deferred: BTreeSet::new(),
            next_eval: now + FIRST_EVAL,
            capable: false,
            idle_reported: false,
            arrivals: BTreeMap::new(),
            asked: BTreeMap::new(),
            gave_up: BTreeSet::new(),
            queue: VecDeque::new(),
            last_send: None,
        }
    }

    /// Full mode: sends `ids` with interval 0 (the FC's default), paced like the disables.
    pub(crate) fn resetting(now: Instant, ids: impl IntoIterator<Item = u32>) -> Self {
        let mut l = Self::new(now, false);
        l.observe = false;
        l.queue = ids.into_iter().map(|id| (id, 0.0)).collect();
        l
    }

    pub(crate) fn on_interval_accepted(&mut self) {
        self.capable = true;
    }

    /// Counts a frame of this vehicle's autopilot component; other components never count.
    pub(crate) fn on_frame(&mut self, header: &MavHeader, sysid: u8, compid: u8, msg_id: u32, now: Instant) {
        if !self.observe || !super::modes::from_autopilot(header, sysid, compid) || !may_disable(msg_id) {
            return;
        }
        let times = self.arrivals.entry(msg_id).or_default();
        if times.len() == MIN_ARRIVALS {
            times.pop_front();
        }
        times.push_back(now);
    }

    /// `None` when not due. `active` is false where the listener must stay off (an INAV link).
    pub(crate) fn evaluate(&mut self, now: Instant, active: bool) -> Option<Evaluation> {
        if !self.observe || now < self.next_eval {
            return None;
        }
        self.next_eval = now + EVAL_INTERVAL;
        if !active {
            return None;
        }
        if !self.capable {
            if self.idle_reported {
                return None;
            }
            self.idle_reported = true;
            return Some(Evaluation { idle: true, ..Evaluation::default() });
        }
        let mut ev = Evaluation::default();
        let terrain_request_live = self.arrivals.get(&TERRAIN_REQUEST).is_some_and(|t| streaming(t, now));
        for (&id, times) in &self.arrivals {
            let Some(&first) = times.front() else { continue };
            if !streaming(times, now) || self.gave_up.contains(&id) || self.queue.iter().any(|q| q.0 == id) {
                continue;
            }
            if self.ardupilot {
                if !ARDUPILOT_ADDRESSABLE.contains(&id) {
                    continue;
                }
                if ARDUPILOT_FROM_46.contains(&id) && self.deferred.insert(id) {
                    continue;
                }
                if id == TERRAIN_REPORT
                    && (terrain_request_live || self.queue.iter().any(|q| q.0 == TERRAIN_REQUEST))
                {
                    continue;
                }
            }
            match self.asked.get(&id) {
                // Asked again only a full window later, on arrivals that all came after the ask.
                Some(&(_, at)) if now.duration_since(at) < WINDOW || first <= at => {}
                Some(&(n, _)) if n >= MAX_ASKS => {
                    self.gave_up.insert(id);
                    ev.gave_up.push(id);
                }
                _ => {
                    self.queue.push_back((id, -1.0));
                    ev.queued.push(id);
                }
            }
        }
        Some(ev)
    }

    /// The next (id, interval µs) to send, paced. `hold` while a mission transfer runs or the link is INAV.
    pub(crate) fn next_send(&mut self, now: Instant, hold: bool) -> Option<(u32, f32)> {
        if hold || self.last_send.is_some_and(|t| now.duration_since(t) < SEND_GAP) {
            return None;
        }
        let (id, interval) = self.queue.pop_front()?;
        if self.observe {
            let asks = self.asked.get(&id).map_or(0, |a| a.0);
            self.asked.insert(id, (asks + 1, now));
        }
        self.last_send = Some(now);
        Some((id, interval))
    }

    /// After a reboot-length silence the FC may be back at its default streams: the asks start from zero.
    pub(crate) fn forget_asks(&mut self) {
        self.asked.clear();
        self.gave_up.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYS: u8 = 1;
    const AP: u8 = 1;

    fn header(sysid: u8, compid: u8) -> MavHeader {
        MavHeader { system_id: sysid, component_id: compid, sequence: 0 }
    }

    /// `n` arrivals of `id`, 100 ms apart, ending at `end`.
    fn feed(l: &mut StreamListener, id: u32, n: u32, end: Instant) {
        for i in (0..n).rev() {
            l.on_frame(&header(SYS, AP), SYS, AP, id, end - Duration::from_millis(100 * i as u64));
        }
    }

    fn capable(t0: Instant) -> StreamListener {
        let mut l = StreamListener::new(t0, false);
        l.on_interval_accepted();
        l
    }

    fn drain(l: &mut StreamListener, mut now: Instant) -> Vec<u32> {
        let mut sent = Vec::new();
        for _ in 0..64 {
            now += SEND_GAP;
            if let Some((id, interval)) = l.next_send(now, false) {
                assert_eq!(interval, -1.0);
                sent.push(id);
            }
        }
        sent
    }

    #[test]
    fn protected_and_wanted_are_never_chosen() {
        let t0 = Instant::now();
        let mut l = capable(t0);
        let t = t0 + FIRST_EVAL;
        for id in [0, 22, 77, 253, 111, 110, 148, 244, 242, 435, 437, 385, 44, 73, 30, 33, 74, 168, 231, 245] {
            feed(&mut l, id, 10, t);
        }
        let ev = l.evaluate(t, true).expect("due");
        assert!(ev.queued.is_empty(), "{:?}", ev.queued);
        for id in PROTECTED {
            assert!(!may_disable(*id), "{} protected", id);
        }
    }

    #[test]
    fn first_look_waits_and_the_threshold_counts() {
        let t0 = Instant::now();
        let mut l = capable(t0);
        feed(&mut l, 164, 3, t0 + Duration::from_secs(4));
        feed(&mut l, 11030, 2, t0 + Duration::from_secs(4));
        assert_eq!(l.evaluate(t0 + Duration::from_secs(4), true), None, "not due before FIRST_EVAL");
        let ev = l.evaluate(t0 + FIRST_EVAL, true).expect("due");
        assert_eq!(ev.queued, vec![164], "two arrivals are not a stream");
        // Three arrivals spread wider than the window are not a stream either.
        let t = t0 + FIRST_EVAL + EVAL_INTERVAL;
        for s in [0u64, 3, 6] {
            l.on_frame(&header(SYS, AP), SYS, AP, 11020, t - Duration::from_secs(6) + Duration::from_secs(s));
        }
        assert!(l.evaluate(t, true).expect("due").queued.is_empty());
        // A 0.5 Hz stream whose oldest counted arrival is older than the window still is one.
        let t = t + EVAL_INTERVAL;
        for ms in [5500u64, 3500, 1500] {
            l.on_frame(&header(SYS, AP), SYS, AP, 230, t - Duration::from_millis(ms));
        }
        assert_eq!(l.evaluate(t, true).expect("due").queued, vec![230]);
        // Arrivals that stopped a window ago are not.
        let t = t + EVAL_INTERVAL;
        for ms in [8000u64, 7000, 6000] {
            l.on_frame(&header(SYS, AP), SYS, AP, 380, t - Duration::from_millis(ms));
        }
        assert!(l.evaluate(t, true).expect("due").queued.is_empty());
    }

    #[test]
    fn other_components_and_vehicles_are_ignored() {
        let t0 = Instant::now();
        let mut l = capable(t0);
        let t = t0 + FIRST_EVAL;
        for i in 0..5 {
            let at = t - Duration::from_millis(100 * i);
            l.on_frame(&header(SYS, 68), SYS, AP, 109, at); // a radio on the FC's sysid
            l.on_frame(&header(SYS, 154), SYS, AP, 265, at); // a gimbal
            l.on_frame(&header(2, AP), SYS, AP, 164, at); // another vehicle
        }
        assert!(l.evaluate(t, true).expect("due").queued.is_empty());
    }

    #[test]
    fn asks_again_while_it_arrives_and_gives_up_after_three() {
        let t0 = Instant::now();
        let mut l = capable(t0);
        let mut t = t0 + FIRST_EVAL;
        feed(&mut l, 164, 5, t);
        assert_eq!(l.evaluate(t, true).expect("due").queued, vec![164]);
        assert_eq!(drain(&mut l, t), vec![164]);
        for ask in 2..=MAX_ASKS {
            t += EVAL_INTERVAL;
            feed(&mut l, 164, 5, t);
            assert_eq!(l.evaluate(t, true).expect("due").queued, vec![164], "ask {}", ask);
            assert_eq!(drain(&mut l, t), vec![164]);
        }
        t += EVAL_INTERVAL;
        feed(&mut l, 164, 5, t);
        let ev = l.evaluate(t, true).expect("due");
        assert_eq!((ev.queued, ev.gave_up), (vec![], vec![164]));
        t += EVAL_INTERVAL;
        feed(&mut l, 164, 5, t);
        assert_eq!(l.evaluate(t, true).expect("due"), Evaluation::default(), "the give-up is reported once");
    }

    #[test]
    fn a_stream_that_stopped_is_not_asked_again() {
        let t0 = Instant::now();
        let mut l = capable(t0);
        let t = t0 + FIRST_EVAL;
        feed(&mut l, 164, 5, t);
        l.evaluate(t, true);
        assert_eq!(drain(&mut l, t), vec![164]);
        assert!(l.evaluate(t + EVAL_INTERVAL, true).expect("due").queued.is_empty());
    }

    #[test]
    fn sends_are_paced_and_held_during_a_mission_transfer() {
        let t0 = Instant::now();
        let mut l = capable(t0);
        let t = t0 + FIRST_EVAL;
        feed(&mut l, 164, 5, t);
        feed(&mut l, 11030, 5, t);
        l.evaluate(t, true);
        assert_eq!(l.next_send(t, true), None, "held");
        assert_eq!(l.next_send(t, false), Some((164, -1.0)));
        assert_eq!(l.next_send(t + Duration::from_millis(50), false), None, "gap");
        assert_eq!(l.next_send(t + SEND_GAP, false), Some((11030, -1.0)));
    }

    #[test]
    fn a_full_mode_reset_drains_paced_and_observes_nothing() {
        let t0 = Instant::now();
        let mut l = StreamListener::resetting(t0, [164, 11020]);
        l.on_interval_accepted();
        let t = t0 + FIRST_EVAL;
        feed(&mut l, 31, 10, t);
        assert_eq!(l.evaluate(t, true), None);
        assert_eq!(l.next_send(t, true), None, "held during a mission transfer");
        assert_eq!(l.next_send(t, false), Some((164, 0.0)));
        assert_eq!(l.next_send(t + SEND_GAP, false), Some((11020, 0.0)));
        assert_eq!(l.next_send(t + 2 * SEND_GAP, false), None);
        assert_eq!(l.evaluate(t + EVAL_INTERVAL, true), None);
    }

    #[test]
    fn stays_off_without_an_accepted_interval_or_on_inav() {
        let t0 = Instant::now();
        let mut l = StreamListener::new(t0, false);
        let t = t0 + FIRST_EVAL;
        feed(&mut l, 164, 5, t);
        assert_eq!(l.evaluate(t, true), Some(Evaluation { idle: true, ..Evaluation::default() }));
        assert_eq!(l.evaluate(t + EVAL_INTERVAL, true), None, "idle is reported once");
        l.on_interval_accepted();
        let t = t + 2 * EVAL_INTERVAL;
        feed(&mut l, 164, 5, t);
        assert_eq!(l.evaluate(t, false), None, "inactive (INAV)");
        let t = t + EVAL_INTERVAL;
        feed(&mut l, 164, 5, t);
        assert_eq!(l.evaluate(t, true).expect("due").queued, vec![164]);
    }

    #[test]
    fn ardupilot_asks_only_addressable_ids_and_4_6_ids_a_look_later() {
        let t0 = Instant::now();
        let mut l = StreamListener::new(t0, true);
        l.on_interval_accepted();
        let mut t = t0 + FIRST_EVAL;
        for id in [133, 136, 251, 11031, 11030] {
            feed(&mut l, id, 5, t);
        }
        assert_eq!(l.evaluate(t, true).expect("due").queued, vec![133, 11030]);
        drain(&mut l, t);
        // TERRAIN_REPORT still arriving at the next look: a 4.6+ FC, where it has its own slot.
        t += EVAL_INTERVAL;
        for id in [136, 251, 11031] {
            feed(&mut l, id, 5, t);
        }
        assert_eq!(l.evaluate(t, true).expect("due").queued, vec![136]);
        // While TERRAIN_REQUEST still streams (its disable was lost), 136 keeps waiting.
        let mut l = StreamListener::new(t0, true);
        l.on_interval_accepted();
        let mut t = t0 + FIRST_EVAL;
        feed(&mut l, 133, 5, t);
        feed(&mut l, 136, 5, t);
        l.evaluate(t, true);
        drain(&mut l, t);
        t += EVAL_INTERVAL;
        feed(&mut l, 133, 5, t);
        feed(&mut l, 136, 5, t);
        assert_eq!(l.evaluate(t, true).expect("due").queued, vec![133]);
        // On 4.5 it stopped with TERRAIN_REQUEST and is never asked.
        let mut l = StreamListener::new(t0, true);
        l.on_interval_accepted();
        let t = t0 + FIRST_EVAL;
        feed(&mut l, 133, 5, t);
        feed(&mut l, 136, 5, t);
        assert_eq!(l.evaluate(t, true).expect("due").queued, vec![133]);
        assert!(l.evaluate(t + EVAL_INTERVAL, true).expect("due").queued.is_empty());
    }

    #[test]
    fn a_reboot_resets_the_asks() {
        let t0 = Instant::now();
        let mut l = capable(t0);
        let mut t = t0 + FIRST_EVAL;
        for _ in 0..=MAX_ASKS {
            feed(&mut l, 164, 5, t);
            l.evaluate(t, true);
            drain(&mut l, t);
            t += EVAL_INTERVAL;
        }
        l.forget_asks();
        feed(&mut l, 164, 5, t);
        assert_eq!(l.evaluate(t, true).expect("due").queued, vec![164]);
    }
}
