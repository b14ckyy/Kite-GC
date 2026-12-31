// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// One vehicle's SET_MESSAGE_INTERVAL path: one command in flight, the next once a COMMAND_ACK for it arrived (any
// result), resent on timeout. ArduPilot drops ACKs silently while its TX buffer is full. A vehicle that has never
// acknowledged one (released INAV ignores COMMAND_LONG) gets the rest paced without waiting.

use std::collections::VecDeque;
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
    /// This id went unanswered `MAX_TRIES` times on a vehicle that does acknowledge.
    GaveUp(u32),
}

#[derive(Clone, Copy)]
struct Item {
    id: u32,
    interval: f32,
    /// Part of a level's plan (replaced by the next plan), else a listener request.
    plan: bool,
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
        }
    }

    /// Replaces the plan entries still queued and goes ahead of the listener's requests.
    pub(crate) fn queue_plan(&mut self, entries: &[(u32, f32)]) {
        let rest: Vec<Item> = self.queue.drain(..).filter(|i| !i.plan).collect();
        self.queue.extend(entries.iter().map(|&(id, interval)| Item { id, interval, plan: true }));
        self.queue.extend(rest);
    }

    pub(crate) fn push(&mut self, id: u32, interval: f32) {
        self.queue.push_back(Item { id, interval, plan: false });
    }

    /// A COMMAND_ACK for SET_MESSAGE_INTERVAL from this vehicle's autopilot, addressed to Kite.
    pub(crate) fn on_ack(&mut self, now: Instant, accepted: bool) {
        self.acked = true;
        self.accepted |= accepted;
        self.unacked = false;
        let Some(f) = self.in_flight.take() else { return };
        // A resent command's ACK may answer either try: no round-trip sample from it.
        if f.tries == 1 {
            let rtt = now.duration_since(f.sent_at);
            let srtt = self.srtt.map_or(rtt, |s| (s * 3 + rtt) / 4);
            self.srtt = Some(srtt);
            self.timeout = (srtt * 3).clamp(MIN_TIMEOUT, MAX_TIMEOUT);
        }
    }

    /// The (id, interval µs) to write now, if any. `hold` (a mission transfer runs) pauses sends and resends.
    pub(crate) fn poll(&mut self, now: Instant, hold: bool) -> (Option<(u32, f32)>, Option<SenderNote>) {
        if hold {
            return (None, None);
        }
        let mut note = None;
        if let Some(f) = self.in_flight.as_mut() {
            if now.duration_since(f.sent_at) < self.timeout {
                return (None, None);
            }
            if f.tries < MAX_TRIES {
                f.tries += 1;
                f.sent_at = now;
                self.timeout = (self.timeout * 3 / 2).min(MAX_TIMEOUT);
                self.last_send = Some(now);
                return (Some((f.item.id, f.item.interval)), None);
            }
            let id = f.item.id;
            self.in_flight = None;
            if self.acked {
                self.failures += 1;
                note = Some(SenderNote::GaveUp(id));
            } else {
                self.unacked = true;
                note = Some(SenderNote::NeverAcked);
            }
        }
        if self.unacked && self.last_send.is_some_and(|t| now.duration_since(t) < UNACKED_GAP) {
            return (None, note);
        }
        let Some(item) = self.queue.pop_front() else { return (None, note) };
        if !self.unacked {
            self.in_flight = Some(InFlight { item, tries: 1, sent_at: now });
        }
        self.last_send = Some(now);
        (Some((item.id, item.interval)), note)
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

    #[test]
    fn one_in_flight_until_its_ack() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        s.queue_plan(&[(30, 200_000.0), (33, 500_000.0)]);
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
        s.queue_plan(&[(193, 1.0), (30, 1.0)]);
        s.poll(t0, false);
        s.on_ack(t0 + ms(100), false); // DENIED: PX4 has no EKF_STATUS_REPORT
        assert!(s.acked() && !s.accepted());
        assert_eq!(s.poll(t0 + ms(100), false).0, Some((30, 1.0)));
        s.on_ack(t0 + ms(200), true);
        assert!(s.accepted());
    }

    #[test]
    fn resends_on_timeout_and_gives_up_after_three_tries() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        s.queue_plan(&[(1, 900_000.0)]);
        s.poll(t0, false);
        s.on_ack(t0 + ms(500), true); // the vehicle acknowledges: no never-ACK fallback below
        s.queue_plan(&[(24, 1_000_000.0), (42, 900_000.0)]);
        let mut t = t0 + ms(500);
        assert_eq!(s.poll(t, false).0, Some((24, 1_000_000.0)));
        for _ in 1..MAX_TRIES {
            let timeout = s.timeout();
            assert_eq!(s.poll(t + timeout - ms(1), false), (None, None));
            t += timeout;
            assert_eq!(s.poll(t, false), (Some((24, 1_000_000.0)), None), "resend");
        }
        t += s.timeout();
        assert_eq!(s.poll(t, false), (Some((42, 900_000.0)), Some(SenderNote::GaveUp(24))), "moves on");
        assert_eq!(s.failures(), 1);
    }

    #[test]
    fn timeout_follows_the_measured_round_trip() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        assert_eq!(s.timeout(), FIRST_TIMEOUT);
        s.queue_plan(&[(30, 1.0), (33, 1.0), (24, 1.0)]);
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
    fn paused_during_a_mission_transfer() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        s.queue_plan(&[(30, 1.0)]);
        assert_eq!(s.poll(t0, true), (None, None));
        assert_eq!(s.poll(t0, false).0, Some((30, 1.0)));
        // No resend while held, even past the timeout; it goes out once the transfer is over.
        assert_eq!(s.poll(t0 + FIRST_TIMEOUT * 2, true), (None, None));
        assert_eq!(s.poll(t0 + FIRST_TIMEOUT * 2, false).0, Some((30, 1.0)));
    }

    #[test]
    fn never_acked_falls_back_to_paced_sends_and_says_so_once() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        s.queue_plan(&[(30, 1.0), (33, 1.0), (24, 1.0)]);
        let mut t = t0;
        let mut writes = 0;
        let mut notes = Vec::new();
        for _ in 0..2000 {
            let (send, note) = s.poll(t, false);
            writes += usize::from(send.is_some());
            notes.extend(note);
            t += ms(50);
        }
        assert_eq!(notes, vec![SenderNote::NeverAcked]);
        assert_eq!(writes, MAX_TRIES as usize + 2, "three tries of the first, then one write each");
        assert!(!s.busy() && s.failures() == 0 && !s.acked());
        // Listener requests on such a link are paced, never awaited.
        s.push(164, -1.0);
        s.push(11030, -1.0);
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
        s.queue_plan(&[(30, 1.0), (33, 1.0), (24, 1.0)]);
        s.push(164, -1.0);
        assert_eq!(s.poll(t0, false).0, Some((30, 1.0)));
        s.queue_plan(&[(30, 2.0), (124, -1.0)]);
        assert_eq!(s.queue_len(), 4, "in flight + two plan entries + one listener request");
        let mut sent = Vec::new();
        let mut t = t0;
        while s.busy() {
            s.on_ack(t, true);
            t += ms(10);
            if let (Some(x), _) = s.poll(t, false) {
                sent.push(x);
            }
        }
        assert_eq!(sent, vec![(30, 2.0), (124, -1.0), (164, -1.0)]);
    }

    #[test]
    fn plan_pending_ignores_listener_requests() {
        let t0 = Instant::now();
        let mut s = IntervalSender::new();
        s.push(164, -1.0);
        assert!(s.busy() && !s.plan_pending());
        s.queue_plan(&[(30, 1.0)]);
        assert!(s.plan_pending());
        s.poll(t0, false);
        assert!(s.plan_pending(), "in flight");
        s.on_ack(t0, true);
        assert!(!s.plan_pending() && s.busy());
    }
}
