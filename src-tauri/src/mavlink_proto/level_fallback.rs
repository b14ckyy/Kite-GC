// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Automatic Low Bandwidth while the user's level is Standard (Dev-Docs active/MAVLINK_STREAM_RATES.md), decided by
// the primary vehicle's ATTITUDE arrival rate. A window in which the FC stretches its streams by itself, a stall or a
// plan still going out does not count: the average starts again after it. Session state only.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(30);
const DOWN_BELOW: f64 = 0.5;
const PROBE_FROM: f64 = 0.8;
const PROBE_EVERY: Duration = Duration::from_secs(300);
const PROBE_FOR: Duration = Duration::from_secs(15);
/// Above `DOWN_BELOW`, so a link at the edge does not swing between the levels every probe.
const PROBE_HOLDS: f64 = 0.6;
/// No frame at all for this long is link loss, not low bandwidth (the stall watchdog's threshold).
pub(crate) const STALL: Duration = Duration::from_secs(3);
/// A gap this long postpones a decision that falls into it, so a starting stall cannot tip it.
const QUIET: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Standard,
    Low,
    /// Standard rates for `PROBE_FOR` while the effective level is still Low.
    Probe,
}

impl Phase {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Phase::Standard => "standard",
            Phase::Low => "low",
            Phase::Probe => "probe",
        }
    }
}

/// Which plan the link gets now; `notify` only for a real change of the effective level.
#[derive(Debug, PartialEq)]
pub(crate) enum Switch {
    ToLow { notify: bool },
    ToStandard { notify: bool },
}

pub(crate) struct Fallback {
    target_hz: f64,
    phase: Phase,
    arrivals: VecDeque<Instant>,
    /// Start of the counted span; `None` while it does not count.
    since: Option<Instant>,
    next_probe: Instant,
    /// The probe's clock, started once its plan went out.
    probe_from: Option<Instant>,
    measured_hz: Option<f64>,
}

impl Fallback {
    pub(crate) fn new(target_hz: f64) -> Self {
        Self {
            target_hz,
            phase: Phase::Standard,
            arrivals: VecDeque::new(),
            since: None,
            next_probe: Instant::now(),
            probe_from: None,
            measured_hz: None,
        }
    }

    pub(crate) fn phase(&self) -> Phase {
        self.phase
    }

    /// The last full-window average; the probe's rate while one runs.
    pub(crate) fn measured_hz(&self) -> Option<f64> {
        self.measured_hz
    }

    pub(crate) fn on_attitude(&mut self, now: Instant) {
        self.arrivals.push_back(now);
        while self.arrivals.front().is_some_and(|&t| now.duration_since(t) > WINDOW) {
            self.arrivals.pop_front();
        }
    }

    fn restart(&mut self) {
        self.since = None;
        self.arrivals.clear();
    }

    /// The FC rebooted and gets its plan again: nothing so far counts, a running probe starts over.
    pub(crate) fn restart_window(&mut self) {
        self.probe_from = None;
        self.restart();
    }

    fn go_low(&mut self, now: Instant, notify: bool) -> Option<Switch> {
        self.phase = Phase::Low;
        self.next_probe = now + PROBE_EVERY;
        self.restart();
        Some(Switch::ToLow { notify })
    }

    /// `plan_pending`: the last switch's plan is still going out. `fc_busy`: a mission transfer, a parameter read or
    /// a MAVFTP session runs. `silent_for`: since the primary's last frame.
    pub(crate) fn tick(&mut self, now: Instant, plan_pending: bool, fc_busy: bool, silent_for: Duration) -> Option<Switch> {
        let stalled = silent_for >= STALL;
        if self.phase == Phase::Probe {
            if fc_busy || stalled {
                return self.go_low(now, false);
            }
            if plan_pending {
                self.probe_from = None;
                self.restart();
                return None;
            }
            let start = *self.probe_from.get_or_insert(now);
            self.since.get_or_insert(start);
            let counted = self.arrivals.iter().filter(|&&t| t >= start).count() as f64;
            let elapsed = now.duration_since(start);
            self.measured_hz = Some(counted / elapsed.as_secs_f64().max(1.0));
            if elapsed < PROBE_FOR || silent_for >= QUIET {
                return None;
            }
            self.probe_from = None;
            if counted / elapsed.as_secs_f64() >= PROBE_HOLDS * self.target_hz {
                self.phase = Phase::Standard;
                self.restart();
                return Some(Switch::ToStandard { notify: true });
            }
            return self.go_low(now, false);
        }

        if plan_pending || fc_busy || stalled {
            self.restart();
            return None;
        }
        let since = *self.since.get_or_insert(now);
        if now.duration_since(since) < WINDOW || silent_for >= QUIET {
            return None;
        }
        let rate = self.arrivals.iter().filter(|&&t| now.duration_since(t) < WINDOW).count() as f64 / WINDOW.as_secs_f64();
        self.measured_hz = Some(rate);
        match self.phase {
            Phase::Standard if rate < DOWN_BELOW * self.target_hz => self.go_low(now, true),
            Phase::Low if now >= self.next_probe && rate >= PROBE_FROM * self.target_hz => {
                self.phase = Phase::Probe;
                self.probe_from = None;
                self.restart();
                Some(Switch::ToStandard { notify: false })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TARGET: f64 = 5.0;
    const STEP: Duration = Duration::from_millis(50);

    struct Sim {
        f: Fallback,
        t: Instant,
        next_att: Instant,
        last_frame: Instant,
        switches: Vec<(Duration, Switch)>,
        t0: Instant,
    }

    impl Sim {
        fn new() -> Self {
            let t0 = Instant::now();
            Self { f: Fallback::new(TARGET), t: t0, next_att: t0, last_frame: t0, switches: Vec::new(), t0 }
        }

        /// Runs `secs` with ATTITUDE at `hz` (0 = nothing at all), the handler ticking every 50 ms.
        fn run(&mut self, secs: f64, hz: f64, plan_pending: bool, fc_busy: bool) {
            let end = self.t + Duration::from_secs_f64(secs);
            while self.t < end {
                if hz > 0.0 && self.t >= self.next_att {
                    self.f.on_attitude(self.t);
                    self.last_frame = self.t;
                    self.next_att = self.t + Duration::from_secs_f64(1.0 / hz);
                }
                if let Some(s) = self.f.tick(self.t, plan_pending, fc_busy, self.t.duration_since(self.last_frame)) {
                    self.switches.push((self.t.duration_since(self.t0), s));
                }
                self.t += STEP;
            }
        }

        fn take(&mut self) -> Vec<Switch> {
            self.switches.drain(..).map(|s| s.1).collect()
        }
    }

    #[test]
    fn falls_back_after_30_s_under_half_the_target() {
        let mut s = Sim::new();
        s.run(29.0, 2.0, false, false);
        assert!(s.take().is_empty(), "not before the window is full");
        s.run(2.0, 2.0, false, false);
        assert_eq!(s.take(), vec![Switch::ToLow { notify: true }]);
        assert_eq!(s.f.phase(), Phase::Low);
    }

    #[test]
    fn stays_at_standard_above_half_the_target() {
        let mut s = Sim::new();
        s.run(120.0, 3.0, false, false);
        assert!(s.take().is_empty());
        assert!(s.f.measured_hz().is_some_and(|r| r > 2.6 && r < 3.1), "{:?}", s.f.measured_hz());
    }

    #[test]
    fn excluded_windows_restart_the_average() {
        let mut s = Sim::new();
        s.run(20.0, 1.0, false, false);
        s.run(5.0, 1.0, false, true); // a parameter read
        s.run(20.0, 1.0, false, false);
        s.run(5.0, 1.0, true, false); // a plan going out
        s.run(20.0, 1.0, false, false);
        assert!(s.take().is_empty(), "no 30 s span without an excluded window");
        s.run(11.0, 1.0, false, false);
        assert_eq!(s.take(), vec![Switch::ToLow { notify: true }]);
    }

    #[test]
    fn a_stall_is_link_loss_not_low_bandwidth() {
        let mut s = Sim::new();
        s.run(25.0, 5.0, false, false);
        s.run(60.0, 0.0, false, false);
        assert!(s.take().is_empty(), "silence is never averaged");
        // Frames resume: a fresh window, no decision in its first 30 s.
        s.run(29.0, 5.0, false, false);
        assert!(s.take().is_empty());
        // A stall starting just before a window ends does not tip it.
        let mut s = Sim::new();
        s.run(28.5, 3.0, false, false);
        s.run(10.0, 0.0, false, false);
        assert!(s.take().is_empty());
    }

    #[test]
    fn no_probe_below_80_percent() {
        let mut s = Sim::new();
        s.run(31.0, 1.0, false, false);
        assert_eq!(s.take(), vec![Switch::ToLow { notify: true }]);
        s.run(900.0, 3.5, false, false);
        assert!(s.take().is_empty(), "70 % never probes");
    }

    #[test]
    fn probe_cycle() {
        let mut s = Sim::new();
        s.run(31.0, 1.0, false, false);
        assert_eq!(s.take(), vec![Switch::ToLow { notify: true }]);
        // Healthy again, but the first probe waits for its 5 minutes.
        s.run(298.0, 5.0, false, false);
        assert!(s.take().is_empty());
        s.run(3.0, 5.0, false, false);
        assert_eq!(s.take(), vec![Switch::ToStandard { notify: false }]);
        assert_eq!(s.f.phase(), Phase::Probe);
        // The probe's clock starts once its plan is out; the rate collapses under the Standard rates.
        s.run(4.0, 5.0, true, false);
        s.run(14.9, 1.0, false, false);
        assert!(s.take().is_empty(), "the probe runs its 15 s");
        s.run(0.2, 1.0, false, false);
        assert_eq!(s.take(), vec![Switch::ToLow { notify: false }], "failed probe: back at once, silently");
        // The next probe comes 5 minutes later and holds.
        s.run(299.0, 5.0, false, false);
        assert!(s.take().is_empty());
        s.run(2.0, 5.0, false, false);
        assert_eq!(s.take(), vec![Switch::ToStandard { notify: false }]);
        s.run(15.5, 4.0, false, false);
        assert_eq!(s.take(), vec![Switch::ToStandard { notify: true }]);
        assert_eq!(s.f.phase(), Phase::Standard);
    }

    #[test]
    fn a_probe_holds_only_at_60_percent() {
        let mut s = Sim::new();
        s.run(31.0, 1.0, false, false);
        s.run(299.1, 5.0, false, false); // ends right after the probe started
        assert_eq!(s.take(), vec![Switch::ToLow { notify: true }, Switch::ToStandard { notify: false }]);
        // About 57 %: above the fall-back line, below the hold line.
        s.run(15.5, 3.3, false, false);
        assert_eq!(s.take(), vec![Switch::ToLow { notify: false }]);
        assert!(s.f.measured_hz().is_some_and(|r| r > 2.5 && r < 3.0), "{:?}", s.f.measured_hz());
    }

    #[test]
    fn a_reboot_restarts_the_window() {
        let mut s = Sim::new();
        s.run(25.0, 1.0, false, false);
        s.f.restart_window();
        s.run(25.0, 1.0, false, false);
        assert!(s.take().is_empty(), "the 25 s before the reboot do not count");
        s.run(6.0, 1.0, false, false);
        assert_eq!(s.take(), vec![Switch::ToLow { notify: true }]);
        // A probe in progress starts over.
        s.run(301.0, 5.0, false, false);
        assert_eq!(s.take(), vec![Switch::ToStandard { notify: false }]);
        s.run(10.0, 5.0, false, false);
        s.f.restart_window();
        s.run(10.0, 5.0, false, false);
        assert!(s.take().is_empty(), "the probe's 15 s start again");
        s.run(5.5, 5.0, false, false);
        assert_eq!(s.take(), vec![Switch::ToStandard { notify: true }]);
    }

    #[test]
    fn a_busy_fc_or_a_stall_ends_a_probe_at_low() {
        for busy in [true, false] {
            let mut s = Sim::new();
            s.run(31.0, 1.0, false, false);
            s.run(301.0, 5.0, false, false);
            assert_eq!(s.take(), vec![Switch::ToLow { notify: true }, Switch::ToStandard { notify: false }]);
            s.run(5.0, 5.0, false, false);
            if busy {
                s.run(0.1, 5.0, false, true);
            } else {
                s.run(3.1, 0.0, false, false);
            }
            assert_eq!(s.take(), vec![Switch::ToLow { notify: false }]);
            assert_eq!(s.f.phase(), Phase::Low);
        }
    }
}
