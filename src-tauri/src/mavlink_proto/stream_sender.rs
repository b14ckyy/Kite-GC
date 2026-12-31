// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// One vehicle's SET_MESSAGE_INTERVAL path: one command in flight, the next after any SET_MESSAGE_INTERVAL ACK of the
// vehicle (an ACK names no message id), resent on timeout; ArduPilot drops ACKs silently while its TX buffer is full.
// A vehicle that has never acknowledged one (released INAV ignores COMMAND_LONG) gets the rest paced without waiting.

use std::collections::{BTreeSet, VecDeque};
use std::time::{Duration, Instant};

pub(crate) const MAX_TRIES: u8 = 3;
/// Before the first round trip is measured: an ACK on a slow link (ELRS) can take seconds.
const FIRST_TIMEOUT: Duration = Duration::from_secs(3);
const MIN_TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_TIMEOUT: Duration = Duration::from_secs(8);
/// Pacing while nothing is acknowledged.
const UNACKED_GAP: Duration = Duration::from_millis(150);

#[derive(Debug, PartialEq)]
pub(crate) enum SenderNote {
    /// Once per vehicle: the first command went unanswered `MAX_TRIES` times and nothing was ever acknowledged.
    NeverAcked,
    /// Once the queue has drained: the ids that went unanswered `MAX_TRIES` times on a vehicle that does acknowledge.
    GaveUp(Vec<u32>),
}

#[derive(Clone, Copy)]
struct Item {
    id: u32,
    interval: f32,
    /// Part of a level's plan, else a single request (listener, terrain, landed state).
    plan: bool,
    /// A plan entry a never-acknowledging vehicle does without (the ArduPilot off list and what follows it).
    optional: bool,
}

struct InFlight {
    item: Item,
    tries: u8,
    sent_at: Instant,
}

pub(crate) struct IntervalSender {
    queue: VecDeque<Item>,
    in_flight: Option<InFlight>,
    acked: bool,
    accepted: bool,
    unacked: bool,
    srtt: Option<Duration>,
    timeout: Duration,
    last_send: Option<Instant>,
    failures: u32,
    gave_up: Vec<u32>,
    /// After the ACK of a resent command: one more ACK until then is the earlier copy's.
    swallow_until: Option<Instant>,
}

impl IntervalSender {
    pub(crate) fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            in_flight: None,
            acked: false,
            accepted: false,
            unacked: false,
            srtt: None,
            timeout: FIRST_TIMEOUT,
            last_send: None,
            failures: 0,
            gave_up: Vec::new(),
            swallow_until: None,
        }
    }

    /// Goes ahead of the queued requests. Of the previous plan only entries for ids the new one lacks stay queued.
    /// Entries from `optional_from` on are skipped on a vehicle that never acknowledges.
    pub(crate) fn queue_plan(&mut self, entries: &[(u32, f32)], optional_from: usize) {
        let ids: BTreeSet<u32> = entries.iter().map(|e| e.0).collect();
        let rest: Vec<Item> = self.queue.drain(..).filter(|i| !i.plan || !ids.contains(&i.id)).collect();
        let unacked = self.unacked;
        self.queue.extend(
            entries
                .iter()
                .enumerate()
                .map(|(n, &(id, interval))| Item { id, interval, plan: true, optional: n >= optional_from })
                .filter(|i| !(unacked && i.optional)),
        );
        self.queue.extend(rest);
    }

    pub(crate) fn push(&mut self, id: u32, interval: f32) {
        self.queue.push_back(Item { id, interval, plan: false, optional: false });
    }

    pub(crate) fn push_front(&mut self, id: u32, interval: f32) {
        self.queue.push_front(Item { id, interval, plan: false, optional: false });
    }

    /// A COMMAND_ACK for SET_MESSAGE_INTERVAL from this vehicle's autopilot, addressed to Kite.
    pub(crate) fn on_ack(&mut self, now: Instant, accepted: bool) {
        self.acked = true;
        self.accepted |= accepted;
        self.unacked = false;
        if self.swallow_until.take().is_some_and(|until| now <= until) {
            return;
        }
        let Some(f) = self.in_flight.take() else { return };
        if f.tries == 1 {
            let rtt = now.duration_since(f.sent_at);
            let srtt = self.srtt.map_or(rtt, |s| (s * 3 + rtt) / 4);
            self.srtt = Some(srtt);
            self.timeout = (srtt * 3).clamp(MIN_TIMEOUT, MAX_TIMEOUT);
        } else {
            // A resent command's ACK may answer either try: no round-trip sample, and the other copy's may follow.
            self.swallow_until = Some(now + self.srtt.unwrap_or(MIN_TIMEOUT));
        }
    }

    /// The (id, interval µs) to write now, if any. `hold` (a mission transfer runs) holds the single requests;
    /// plan entries go out regardless.
    pub(crate) fn poll(&mut self, now: Instant, hold: bool) -> (Option<(u32, f32)>, Option<SenderNote>) {
        let mut note = None;
        if let Some(f) = self.in_flight.as_mut() {
            if now.duration_since(f.sent_at) < self.timeout {
                return (None, None);
            }
            if hold && !f.item.plan {
                // Unanswered and held: back in the queue, so it does not keep a plan entry waiting.
                let item = f.item;
                self.in_flight = None;
                self.queue.push_front(item);
            } else if f.tries < MAX_TRIES {
                f.tries += 1;
                f.sent_at = now;
                self.timeout = (self.timeout * 3 / 2).min(MAX_TIMEOUT);
                self.last_send = Some(now);
                return (Some((f.item.id, f.item.interval)), None);
            } else {
                let id = f.item.id;
                self.in_flight = None;
                if self.acked {
                    self.failures += 1;
                    self.gave_up.push(id);
                } else {
                    self.unacked = true;
                    self.queue.retain(|i| !i.optional);
                    note = Some(SenderNote::NeverAcked);
                }
            }
        }
        let paced = self.unacked && self.last_send.is_some_and(|t| now.duration_since(t) < UNACKED_GAP);
        let next = if paced { None } else if hold { self.queue.iter().position(|i| i.plan) } else { Some(0) };
        if let Some(item) = next.and_then(|n| self.queue.remove(n)) {
            if !self.unacked {
                self.in_flight = Some(InFlight { item, tries: 1, sent_at: now });
            }
            self.last_send = Some(now);
            return (Some((item.id, item.interval)), note);
        }
        if note.is_none() && !self.busy() && !self.gave_up.is_empty() {
            note = Some(SenderNote::GaveUp(std::mem::take(&mut self.gave_up)));
        }
        (None, note)
    }

    pub(crate) fn busy(&self) -> bool {
        self.in_flight.is_some() || !self.queue.is_empty()
    }

    /// A plan entry is queued or awaits its ACK.
    pub(crate) fn plan_pending(&self) -> bool {
        self.in_flight.as_ref().is_some_and(|f| f.item.plan) || self.queue.iter().any(|i| i.plan)
    }

    /// The vehicle has acknowledged a SET_MESSAGE_INTERVAL, with any result.
    pub(crate) fn acked(&self) -> bool {
        self.acked
    }

    /// The vehicle has accepted one: its plans take effect.
    pub(crate) fn accepted(&self) -> bool {
        self.accepted
    }

    pub(crate) fn queue_len(&self) -> usize {
        self.queue.len() + usize::from(self.in_flight.is_some())
    }

    pub(crate) fn failures(&self) -> u32 {
        self.failures
    }

    pub(crate) fn timeout(&self) -> Duration {
        self.timeout
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// A plan without optional entries.
    fn plan(s: &mut IntervalSender, entries: &[(u32, f32)]) {
        s.queue_plan(entries, entries.len());
    }

    #[test]
    fn one_in_flight_until_its_ack() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        plan(&mut s, &[(30, 200_000.0), (33, 500_000.0)]);
        assert_eq!(s.poll(t0, false), (Some((30, 200_000.0)), None));
        assert_eq!(s.poll(t0 + ms(100), false), (None, None), "waits for the ACK");
        s.on_ack(t0 + ms(200), true);
        assert_eq!(s.poll(t0 + ms(200), false), (Some((33, 500_000.0)), None));
        s.on_ack(t0 + ms(400), true);
        assert!(!s.busy() && !s.plan_pending() && s.acked());
        assert_eq!(s.timeout(), MIN_TIMEOUT, "a fast link floors the timeout");
    }

    #[test]
    fn any_result_ends_the_wait_but_only_accepted_counts() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        plan(&mut s, &[(193, 1.0), (30, 1.0)]);
        s.poll(t0, false);
        s.on_ack(t0 + ms(100), false); // DENIED: PX4 has no EKF_STATUS_REPORT
        assert!(s.acked() && !s.accepted());
        assert_eq!(s.poll(t0 + ms(100), false).0, Some((30, 1.0)));
        s.on_ack(t0 + ms(200), true);
        assert!(s.accepted());
    }

    #[test]
    fn resends_on_timeout_gives_up_after_three_tries_and_reports_once_drained() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        plan(&mut s, &[(1, 900_000.0)]);
        s.poll(t0, false);
        s.on_ack(t0 + ms(500), true); // the vehicle acknowledges: no never-ACK fallback below
        plan(&mut s, &[(24, 1_000_000.0), (42, 900_000.0), (65, 900_000.0)]);
        let mut t = t0 + ms(500);
        assert_eq!(s.poll(t, false).0, Some((24, 1_000_000.0)));
        for _ in 1..MAX_TRIES {
            let timeout = s.timeout();
            assert_eq!(s.poll(t + timeout - ms(1), false), (None, None));
            t += timeout;
            assert_eq!(s.poll(t, false), (Some((24, 1_000_000.0)), None), "resend");
        }
        t += s.timeout();
        assert_eq!(s.poll(t, false), (Some((42, 900_000.0)), None), "moves on, the warning waits for the drain");
        for _ in 1..MAX_TRIES {
            t += s.timeout();
            s.poll(t, false);
        }
        t += s.timeout();
        assert_eq!(s.poll(t, false).0, Some((65, 900_000.0)));
        s.on_ack(t, true);
        assert_eq!(s.poll(t, false), (None, Some(SenderNote::GaveUp(vec![24, 42]))), "one note for the drain");
        assert_eq!(s.poll(t, false), (None, None));
        assert_eq!(s.failures(), 2);
    }

    #[test]
    fn timeout_follows_the_measured_round_trip() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        assert_eq!(s.timeout(), FIRST_TIMEOUT);
        plan(&mut s, &[(30, 1.0), (33, 1.0), (24, 1.0)]);
        s.poll(t0, false);
        s.on_ack(t0 + ms(2000), true);
        assert_eq!(s.timeout(), ms(6000), "three round trips");
        let t = t0 + ms(2000);
        s.poll(t, false);
        // The resend's ACK gives no sample; the backed-off timeout stays.
        s.poll(t + ms(6000), false);
        let backed_off = s.timeout();
        assert!(backed_off > ms(6000) && backed_off <= MAX_TIMEOUT);
        s.on_ack(t + ms(6100), true);
        assert_eq!(s.timeout(), backed_off);
    }

    #[test]
    fn the_second_ack_of_a_resent_command_is_swallowed() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        plan(&mut s, &[(30, 1.0)]);
        s.poll(t0, false);
        s.on_ack(t0 + ms(400), true); // srtt 400 ms
        plan(&mut s, &[(33, 1.0), (24, 1.0), (42, 1.0)]);
        let t = t0 + ms(400);
        assert_eq!(s.poll(t, false).0, Some((33, 1.0)));
        let t = t + s.timeout();
        assert_eq!(s.poll(t, false).0, Some((33, 1.0)), "resend");
        s.on_ack(t + ms(100), true); // either copy's
        assert_eq!(s.poll(t + ms(100), false).0, Some((24, 1.0)));
        s.on_ack(t + ms(300), true); // the other copy's: does not answer 24
        assert_eq!(s.poll(t + ms(300), false), (None, None), "24 still waits");
        s.on_ack(t + ms(600), true);
        assert_eq!(s.poll(t + ms(600), false).0, Some((42, 1.0)));
        // Past one round trip a further ACK counts again.
        let mut s = IntervalSender::new();
        plan(&mut s, &[(30, 1.0)]);
        s.poll(t0, false);
        s.on_ack(t0 + ms(400), true);
        plan(&mut s, &[(33, 1.0), (24, 1.0)]);
        let t = t0 + ms(400);
        s.poll(t, false);
        let t = t + s.timeout();
        s.poll(t, false);
        s.on_ack(t + ms(100), true);
        assert_eq!(s.poll(t + ms(100), false).0, Some((24, 1.0)));
        s.on_ack(t + ms(900), true);
        assert!(!s.busy(), "an ACK after the window answers 24");
    }

    #[test]
    fn a_mission_transfer_holds_single_requests_but_not_the_plan() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        s.push(164, -1.0);
        plan(&mut s, &[(30, 1.0)]);
        assert_eq!(s.poll(t0, true).0, Some((30, 1.0)), "the plan goes out during a transfer");
        s.on_ack(t0 + ms(100), true);
        assert_eq!(s.poll(t0 + ms(100), true), (None, None), "the listener's request waits");
        assert_eq!(s.poll(t0 + ms(100), false).0, Some((164, -1.0)));
        // An unanswered single request is not resent while held; it steps aside for a plan entry.
        let t = t0 + ms(100) + s.timeout();
        plan(&mut s, &[(33, 1.0)]);
        assert_eq!(s.poll(t, true).0, Some((33, 1.0)));
        s.on_ack(t + ms(50), true);
        assert_eq!(s.poll(t + ms(50), true), (None, None));
        assert_eq!(s.poll(t + ms(50), false).0, Some((164, -1.0)), "after the transfer");
    }

    #[test]
    fn never_acked_falls_back_to_paced_sends_and_says_so_once() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        // Two wanted entries, then the off list and the repeat (optional).
        s.queue_plan(&[(30, 1.0), (33, 1.0), (24, 1.0), (62, -1.0), (27, -1.0), (30, 1.0)], 3);
        let mut t = t0;
        let mut sent = Vec::new();
        let mut notes = Vec::new();
        for _ in 0..2000 {
            let (send, note) = s.poll(t, false);
            sent.extend(send.map(|x| x.0));
            notes.extend(note);
            t += ms(50);
        }
        assert_eq!(notes, vec![SenderNote::NeverAcked]);
        assert_eq!(sent, vec![30, 30, 30, 33, 24], "three tries of the first, the wanted rest once, no off list");
        assert!(!s.busy() && s.failures() == 0 && !s.acked());
        // A later plan on such a link skips its optional part too.
        s.queue_plan(&[(30, 2.0), (62, -1.0)], 1);
        assert_eq!(s.queue_len(), 1);
        assert_eq!(s.poll(t, false).0, Some((30, 2.0)));
        // Single requests are paced, never awaited.
        s.push(164, -1.0);
        s.push(11030, -1.0);
        let t = t + UNACKED_GAP;
        assert_eq!(s.poll(t, false).0, Some((164, -1.0)));
        assert_eq!(s.poll(t + ms(50), false).0, None);
        assert_eq!(s.poll(t + UNACKED_GAP, false).0, Some((11030, -1.0)));
        // A late ACK brings the wait back.
        s.on_ack(t + UNACKED_GAP, true);
        s.push(36, -1.0);
        s.push(62, -1.0);
        assert_eq!(s.poll(t + ms(1000), false).0, Some((36, -1.0)));
        assert_eq!(s.poll(t + ms(2000), false).0, None);
    }

    #[test]
    fn a_new_plan_replaces_the_queued_one_and_goes_first() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        plan(&mut s, &[(30, 1.0), (33, 1.0), (245, 1_000_000.0)]);
        s.push(164, -1.0);
        assert_eq!(s.poll(t0, false).0, Some((30, 1.0)));
        // A switch right after connect: 33 is replaced, the connect-only 245 stays.
        plan(&mut s, &[(30, 2.0), (33, 3.0), (124, -1.0)]);
        assert_eq!(s.queue_len(), 6, "in flight + three new entries + 245 + one listener request");
        let mut sent = Vec::new();
        let mut t = t0;
        while s.busy() {
            s.on_ack(t, true);
            t += ms(10);
            if let (Some(x), _) = s.poll(t, false) {
                sent.push(x);
            }
        }
        assert_eq!(sent, vec![(30, 2.0), (33, 3.0), (124, -1.0), (245, 1_000_000.0), (164, -1.0)]);
    }

    #[test]
    fn single_requests_at_the_front_and_the_back() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        plan(&mut s, &[(30, 1.0)]);
        s.push(164, -1.0);
        s.push_front(133, 2_000_000.0);
        let mut sent = Vec::new();
        let mut t = t0;
        while s.busy() {
            if let (Some(x), _) = s.poll(t, false) {
                sent.push(x.0);
            }
            t += ms(10);
            s.on_ack(t, true);
        }
        assert_eq!(sent, vec![133, 30, 164]);
        assert!(!s.plan_pending());
    }

    #[test]
    fn plan_pending_ignores_single_requests() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        s.push(164, -1.0);
        assert!(s.busy() && !s.plan_pending());
        plan(&mut s, &[(30, 1.0)]);
        assert!(s.plan_pending());
        s.poll(t0, false);
        assert!(s.plan_pending(), "in flight");
        s.on_ack(t0, true);
        assert!(!s.plan_pending() && s.busy());
    }
}
