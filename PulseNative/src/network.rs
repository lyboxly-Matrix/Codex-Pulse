//! Network assessment and reconnect aggregation. Event timestamps and intervals
//! are .NET ticks (100 ns). Session IDs are opaque integers local to a snapshot.
use std::collections::HashMap;

const SECOND: i64 = 10_000_000;
const HISTORY: i64 = 120 * SECOND;
const FRESH: i64 = 90 * SECOND;
const RETRY: i32 = 1;
const FALLBACK: i32 = 2;
const REQUEST: i32 = 3;
const OK: i32 = 4;
const DATA: i32 = 5;
const FAIL: i32 = 6;

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct ProbeSample {
    pub(crate) time: i64,
    pub(crate) handshake: i32,
    pub(crate) response: i32,
    pub(crate) flags: i32, // 1 handshake, 2 response, 4 failed, 8 timeout
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct SessionEvent {
    pub(crate) time: i64,
    pub(crate) duration: f64,
    pub(crate) session: i32,
    pub(crate) kind: i32,
    pub(crate) flags: i32, // 1 issue, 2 HTTP detail, 4 exhausted retries
    pub(crate) index: i32,
}

#[repr(C)]
#[derive(Default)]
pub struct Stats {
    pub(crate) newest: f64,
    pub(crate) median: f64,
    pub(crate) p95: f64,
    pub(crate) jitter: f64,
    pub(crate) count: i32,
    pub(crate) reserved: i32,
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    let n = values.len();
    (values[(n - 1) / 2] + values[n / 2]) / 2.0
}

pub(crate) fn stats(values: &[f64]) -> Stats {
    if values.is_empty() {
        return Stats::default();
    }
    let mut sorted = values.to_vec();
    let mut out = Stats {
        newest: values[0],
        median: median(&mut sorted),
        count: values.len() as i32,
        ..Default::default()
    };
    if values.len() >= 3 {
        let mut jumps: Vec<_> = values.windows(2).map(|w| (w[0] - w[1]).abs()).collect();
        out.p95 = sorted[(values.len() * 95 - 1) / 100];
        out.jitter = median(&mut jumps);
    }
    out
}

#[repr(C)]
#[derive(Default)]
pub struct Assessment {
    pub(crate) response: Stats,
    pub(crate) handshake: Stats,
    pub(crate) socket: Stats,
    pub(crate) score: i32,
    pub(crate) basis: i32,
    pub(crate) stability: i32,
    pub(crate) stability_basis: i32,
    pub(crate) http_index: i32,
    pub(crate) issues: i32,
    pub(crate) successes: i32,
    pub(crate) timeouts: i32,
    pub(crate) source: i32, // 1 confirmed socket, 2 warm HTTPS, 3 cold connection
    pub(crate) modifiers: i32, // 1 slow pair, 2 cold penalty, 4 recovery observation
}

fn bucket(ms: f64, warm: bool) -> i32 {
    let thresholds = if warm {
        [250., 600., 1200., 3000.]
    } else {
        [500., 1200., 2500., 6000.]
    };
    thresholds
        .iter()
        .position(|&t| ms < t)
        .map_or(1, |i| 5 - i as i32)
}

#[derive(Default)]
struct Session {
    recovered: Option<i64>,
    retries: i32,
}

pub(crate) fn assess(
    now: i64,
    since: i64,
    flags: i32,
    probes: &[ProbeSample],
    events: &[SessionEvent],
) -> Assessment {
    let mut out = Assessment {
        http_index: -1,
        ..Default::default()
    };
    if flags & 1 != 0 {
        out.basis = 1;
        return out;
    }
    if flags & 2 != 0 {
        out.basis = 2;
        out.score = 1;
        out.stability = 1;
        return out;
    }
    let mut warm = Vec::with_capacity(7);
    let mut cold = Vec::with_capacity(5);
    let mut sockets = Vec::with_capacity(5);
    let mut consecutive = 0;
    for (i, p) in probes.iter().rev().enumerate() {
        if p.flags & 8 != 0 {
            out.timeouts += 1;
        }
        if p.flags & 4 != 0 && consecutive == i {
            consecutive += 1;
        }
        if p.flags & 2 != 0 && warm.len() < 7 && now - p.time <= FRESH {
            warm.push(p.response as f64);
        }
        if p.flags & 1 != 0 && cold.len() < 5 {
            cold.push(p.handshake as f64);
        }
    }

    // Events are newest first. A later recovery clears only its own session.
    let mut sessions = HashMap::<i32, Session>::new();
    let (mut hard, mut pending) = (false, false);
    let (mut last, mut oldest, mut recovery) = (i64::MAX, 0, i64::MAX);
    let mut next: Option<&SessionEvent> = None;
    for h in events {
        let age = now - h.time;
        if age > HISTORY || h.time < since {
            break;
        }
        if age < -SECOND {
            continue;
        }
        let session = sessions.entry(h.session).or_default();
        if matches!(h.kind, OK | DATA) {
            session.recovered = Some(age);
            out.successes += 1;
            last = last.min(age);
            oldest = oldest.max(age);
            if h.kind == OK
                && h.duration >= 0.
                && sockets.len() < 5
                && (since == 0 || h.duration <= (h.time - since) as f64 / 10000.)
            {
                sockets.push(h.duration);
            }
        }
        if h.flags & 1 != 0 {
            if h.flags & 2 != 0 {
                if age <= FRESH && session.recovered.is_none() && out.http_index < 0 {
                    out.http_index = h.index;
                }
            } else {
                if h.kind == FAIL
                    && next.is_some_and(|n| {
                        n.kind == RETRY && n.session == h.session && n.time - h.time < 2 * SECOND
                    })
                {
                    continue;
                }
                out.issues += 1;
                if let Some(restored) = session.recovered {
                    recovery = recovery.min(restored);
                } else if age <= FRESH {
                    pending = true;
                    if h.kind == RETRY {
                        session.retries += 1;
                    }
                    hard |= session.retries >= 3 || h.kind == FALLBACK || h.flags & 4 != 0;
                }
            }
        }
        next = Some(h);
    }
    out.response = stats(&warm);
    out.handshake = stats(&cold);
    out.socket = stats(&sockets);
    let has_data = out.successes != 0;
    (out.stability, out.stability_basis) = if pending {
        if hard {
            (1, 2)
        } else {
            (2, 1)
        }
    } else if out.http_index >= 0 {
        (0, 3)
    } else if recovery != i64::MAX {
        (
            if recovery < 10 * SECOND {
                2
            } else if recovery < 30 * SECOND {
                3
            } else {
                4
            },
            4,
        )
    } else if has_data && last <= FRESH {
        if out.issues > 0 {
            (3, 5)
        } else {
            (
                if out.successes >= 3 && oldest - last >= 30 * SECOND {
                    5
                } else if out.successes >= 2 {
                    4
                } else {
                    0
                },
                6,
            )
        }
    } else {
        (0, 0)
    };
    if flags & 4 != 0 {
        out.basis = 3;
        out.score = 1;
        return out;
    }
    if pending {
        out.basis = if hard { 4 } else { 5 };
        out.score = if hard { 1 } else { 2 };
        return out;
    }
    if consecutive >= 2 {
        out.basis = 6;
        out.score = if has_data { 2 } else { 1 };
        return out;
    }
    if consecutive == 1
        && probes
            .last()
            .is_some_and(|p| p.flags & 8 != 0 && last > now - p.time)
    {
        out.basis = 7;
        return out;
    }
    if flags & 8 != 0 && !has_data {
        out.basis = 8;
        out.score = 2;
        return out;
    }
    let (values, mid) = if sockets.len() >= 3 {
        out.source = 1;
        (&sockets, out.socket.median)
    } else if warm.len() >= 3 {
        out.source = 2;
        (&warm, out.response.median)
    } else if cold.len() >= 3 {
        out.source = 3;
        (&cold, out.handshake.median)
    } else {
        return out;
    };
    out.basis = 9;
    let hot = out.source == 2;
    let mut score = bucket(mid, hot);
    let newest = bucket(values[0], hot);
    let previous = bucket(values[1], hot);
    let pair = newest.max(previous);
    if pair < score {
        score = pair;
        out.modifiers |= 1;
    }
    if newest > score && previous >= newest {
        score = newest.min(score + 1);
    }
    if out.source != 1 {
        score = score.max(2);
    }
    if hot && cold.len() >= 3 && out.handshake.median >= 2500. {
        score = score.min(3);
        out.modifiers |= 2;
    }
    if recovery < 30 * SECOND {
        score = score.min(if recovery < 10 * SECOND { 3 } else { 4 });
        out.modifiers |= 4;
    }
    out.score = score;
    out
}

// The caller owns the arrays throughout this synchronous call. The CLR may
// pass a null pointer for an empty array. No borrowed pointers are retained.

// Rolling reconnect windows. Callers feed immutable pages in chronological
// order, including 120 s of context before the window. That context can begin
// a retry round but is never counted. A fallback ends a session's active round.
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct RetryEvent {
    pub(crate) time: i64,
    pub(crate) session: i32,
    pub(crate) kind: i32,
    pub(crate) attempt: i32,
    pub(crate) cause: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Round {
    pub(crate) last: i64,
    pub(crate) attempt: i32,
    pub(crate) active: i32,
}

impl Round {
    fn starts(&mut self, e: &RetryEvent) -> bool {
        if e.kind == FALLBACK {
            self.active = 0;
        }
        if e.kind != RETRY {
            return false;
        }
        let start = self.active == 0
            || e.attempt == 1
            || (e.attempt > 0 && self.attempt > 0 && e.attempt <= self.attempt)
            || e.time - self.last > HISTORY;
        *self = Self {
            last: e.time,
            attempt: e.attempt,
            active: 1,
        };
        start
    }
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Counts {
    pub(crate) rounds: i32,
    pub(crate) attempts: i32,
    pub(crate) requests: i32,
    pub(crate) transport: i32,
    pub(crate) timeout: i32,
    pub(crate) unknown: i32,
    pub(crate) fallbacks: i32,
    pub(crate) auth: i32,
    pub(crate) forbidden: i32,
    pub(crate) limited: i32,
    pub(crate) server: i32,
    pub(crate) other_http: i32,
}

impl Counts {
    fn add(&mut self, e: &RetryEvent, start: bool) {
        match e.kind {
            REQUEST => self.requests += 1,
            FALLBACK => self.fallbacks += 1,
            RETRY => {
                self.attempts += 1;
                if !start {
                    return;
                }
                self.rounds += 1;
                // Numeric values correspond to the persisted RetryCause enum.
                match e.cause {
                    1 => self.transport += 1,
                    2 => {
                        self.transport += 1;
                        self.timeout += 1;
                    }
                    3 => self.auth += 1,
                    4 => self.forbidden += 1,
                    5 => self.limited += 1,
                    6 => self.server += 1,
                    7 => self.other_http += 1,
                    _ => self.unknown += 1,
                }
            }
            _ => {}
        }
    }

    pub(crate) fn rate(&self) -> f64 {
        if self.requests == 0 {
            0.
        } else {
            100. * self.rounds as f64 / self.requests as f64
        }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Window {
    pub(crate) from: i64,
    pub(crate) to: i64,
    pub(crate) last_retry: i64,
    pub(crate) session: i32,
    pub(crate) requests_since: i32,
    pub(crate) total: Counts,
    pub(crate) earlier: Counts,
    pub(crate) later: Counts,
}

impl Window {
    pub(crate) fn page(&mut self, events: &[RetryEvent], state: &mut [Round], bars: &mut [Counts]) {
        let span = self.to - self.from;
        if span <= 0 {
            return;
        }
        for e in events {
            if e.time > self.to || (bars.is_empty() && e.time == self.to) {
                break;
            }
            if self.session >= 0 && e.session != self.session {
                continue;
            }
            let Some(round) = state.get_mut(e.session as usize) else {
                continue;
            };
            let start = round.starts(e);
            if e.time < self.from {
                continue;
            }
            self.total.add(e, start);
            if bars.is_empty() {
                continue;
            }
            let index = (((e.time - self.from) as u128 * bars.len() as u128 / span as u128)
                as usize)
                .min(bars.len() - 1);
            bars[index].add(e, start);
            if index < bars.len() / 2 {
                self.earlier.add(e, start);
            } else {
                self.later.add(e, start);
            }
            match e.kind {
                RETRY => {
                    self.last_retry = e.time;
                    self.requests_since = 0;
                }
                REQUEST => self.requests_since += 1,
                _ => {}
            }
        }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Comparison {
    pub(crate) change: f64,
    pub(crate) percent: f64,
    pub(crate) frequency: f64,
    pub(crate) kind: i32,
    pub(crate) reserved: i32,
}

pub(crate) fn compare(w: &Window, since: i64) -> Comparison {
    let hours = (w.to - w.from) as f64 / (3600 * SECOND) as f64;
    let change = w.later.rate() - w.earlier.rate();
    let percent = if w.earlier.rounds == 0 {
        0.
    } else {
        change.abs() * 100. / w.earlier.rate()
    };
    let kind = if since == 0 {
        0
    } else if since > w.from {
        1
    } else if w.earlier.requests < 10 || w.later.requests < 10 {
        2
    } else if change.abs() < 0.005 {
        3
    } else if w.earlier.rounds == 0 {
        4
    } else if change < 0. {
        5
    } else {
        6
    };
    let frequency = if kind < 2 || hours < 1. / 60. {
        -1.
    } else {
        w.total.rounds as f64 / hours
    };
    Comparison {
        change,
        percent,
        frequency,
        kind,
        reserved: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grades_resist_spikes_and_recover_stepwise() {
        let mut probes: Vec<_> = [120, 100, 150, 130, 3500]
            .iter()
            .map(|&x| ProbeSample {
                response: x,
                flags: 2,
                ..Default::default()
            })
            .collect();
        let first = assess(0, 0, 0, &probes, &[]);
        assert_eq!(first.score, 5);
        assert_eq!(first.response.p95, 3500.);
        assert_eq!(first.response.jitter, 35.);
        probes.push(ProbeSample {
            response: 3600,
            flags: 2,
            ..Default::default()
        });
        assert_eq!(assess(0, 0, 0, &probes, &[]).score, 2);
        assert_eq!(bucket(249.99, true), 5);
        assert_eq!(bucket(250., true), 4);
        assert_eq!(bucket(500., false), 4);
    }

    #[test]
    fn session_isolation_and_status_precedence() {
        let mut events = [
            SessionEvent {
                time: 90 * SECOND,
                kind: DATA,
                ..Default::default()
            },
            SessionEvent {
                time: 70 * SECOND,
                session: 1,
                kind: RETRY,
                flags: 1,
                index: 12,
                ..Default::default()
            },
        ];
        let run = |e: &[SessionEvent]| assess(100 * SECOND, 0, 0, &[], e);
        assert_eq!(run(&events).stability, 2);
        events[1].flags = 3;
        assert_eq!(run(&events).http_index, 12);
        events[1].flags = 1;
        events[0].session = 1;
        assert_eq!(run(&events).stability, 3);
    }

    #[test]
    fn page_context_and_window_edges() {
        let mut win = Window {
            from: SECOND,
            to: 4 * SECOND,
            session: -1,
            ..Default::default()
        };
        let mut sessions = [Round::default(); 2];
        let mut bars = [Counts::default(); 12];
        let event = |time, session, kind, attempt| RetryEvent {
            time,
            session,
            kind,
            attempt,
            cause: 2,
        };
        win.page(&[event(0, 0, RETRY, 1)], &mut sessions, &mut bars);
        win.page(
            &[
                event(SECOND, 0, RETRY, 2),
                event(SECOND, 1, RETRY, 1),
                event(2 * SECOND, 0, FALLBACK, 0),
                event(3 * SECOND, 0, RETRY, 3),
                event(4 * SECOND, 1, REQUEST, 0),
            ],
            &mut sessions,
            &mut bars,
        );
        assert_eq!(win.total.attempts, 3);
        assert_eq!(win.total.rounds, 2);
        assert_eq!(win.total.timeout, 2);
        assert_eq!(win.earlier.rounds, 1);
        assert_eq!(win.later.rounds, 1);
        assert_eq!(win.requests_since, 1);
        assert_eq!(bars[11].requests, 1);
        let mut exclusive = Window {
            from: SECOND,
            to: 4 * SECOND,
            session: -1,
            ..Default::default()
        };
        exclusive.page(&[event(4 * SECOND, 0, REQUEST, 0)], &mut sessions, &mut []);
        assert_eq!(exclusive.total.requests, 0);
    }
}

// The policy is owned by the service and advanced synchronously by the UI
// dispatcher. It has no handles and no access to network or configuration I/O.
#[repr(C)]
#[derive(Default)]
pub struct Schedule {
    pub(crate) next_probe: i64,
    pub(crate) next_ping: i64,
    pub(crate) blocked_until: i64,
    pub(crate) last_test: i64,
    pub(crate) failures: i32,
    pub(crate) ticks: u32,
}

pub(crate) mod policy {
    use super::{Schedule, SECOND};

    // Operation, condition and decision codes match MonitorService.cs.
    pub const REQUEST: i32 = 0;
    pub const SNAPSHOT: i32 = 1;
    pub const POLL: i32 = 2;
    pub const PROBED: i32 = 3;
    pub const PINGED: i32 = 4;
    pub const FINISH: i32 = 5;
    pub const ISSUE: i32 = 6;
    const IDLE: i32 = -1;
    const AUTO: i32 = 0;
    const DEEP: i32 = 1;
    const OPTIMIZE: i32 = 2;
    const RESTORE: i32 = 3;

    pub const ACTIVE: i32 = 1;
    pub const ENABLED: i32 = 2;
    pub const PINGING: i32 = 4;
    pub const QUEUED: i32 = 8;
    pub const STOPPING: i32 = 16;
    pub const UNAVAILABLE: i32 = 32;
    pub const CONNECTED: i32 = 64;
    pub const CHANGED: i32 = 128;
    pub const RESTRICTED: i32 = 256;
    pub const FAILED: i32 = 512;

    pub const START: i32 = 1;
    pub const QUEUE: i32 = 2;
    pub const CLOSE: i32 = 4;
    pub const QUICK: i32 = 8;
    pub const KEEP: i32 = 16;
    pub const REUSE: i32 = 32;
    pub const BLOCK: i32 = 64;

    impl Schedule {
        pub fn update(
            &mut self,
            op: i32,
            now: i64,
            at: i64,
            running: i32,
            arg: i32,
            flags: i32,
        ) -> i32 {
            let active = flags & ACTIVE != 0;
            let enabled = flags & ENABLED != 0;
            let pinging = flags & PINGING != 0;
            let busy = running != IDLE;
            let blocked = now < self.blocked_until;
            match op {
                REQUEST => {
                    if flags & STOPPING != 0 || arg == IDLE {
                        return 0;
                    }
                    if busy || pinging {
                        // Keep the first manual request only. Never schedule a
                        // restore behind a running automatic inspection.
                        return if arg != AUTO
                            && flags & QUEUED == 0
                            && (pinging || (running == AUTO && arg != RESTORE))
                        {
                            QUEUE
                        } else {
                            0
                        };
                    }
                    self.last_test = now;
                    if arg == OPTIMIZE && blocked {
                        return START | BLOCK;
                    }
                    let mut plan = START;
                    if active && enabled && !blocked {
                        plan |= KEEP;
                    }
                    if arg == DEEP && now - at < 5 * SECOND {
                        plan |= REUSE;
                    } else if arg != RESTORE {
                        plan |= CLOSE;
                    }
                    return plan;
                }
                SNAPSHOT => {
                    let period = if active || busy { 2 } else { 6 };
                    let sample = self.ticks % period == 0 || flags & (UNAVAILABLE | CHANGED) != 0;
                    self.ticks = self.ticks.wrapping_add(1);
                    return if sample { START } else { 0 };
                }
                POLL => {
                    let mut plan = if !active && now - at > 25 * SECOND {
                        CLOSE
                    } else {
                        0
                    };
                    if !busy && !pinging && enabled && flags & UNAVAILABLE == 0 && !blocked {
                        if active && self.next_probe > now + 46 * SECOND {
                            self.next_probe = now;
                        }
                        if now >= self.next_probe {
                            plan |= START;
                        } else if active && flags & CONNECTED != 0 && now >= self.next_ping {
                            plan |= QUICK;
                        }
                    }
                    return plan;
                }
                PROBED | PINGED => {
                    let failed = flags & FAILED != 0;
                    if flags & RESTRICTED != 0 {
                        self.blocked_until = now + 300 * SECOND;
                    }
                    if op == PROBED {
                        self.failures = if failed {
                            self.failures.saturating_add(1)
                        } else {
                            0
                        };
                    } else if failed && flags & RESTRICTED == 0 {
                        // A peer can simply close an idle keep-alive. Recheck
                        // sooner without counting the close as an outage.
                        self.next_probe = self.next_probe.min(self.last_test + 10 * SECOND);
                    }
                    self.next_ping = now + arg as i64 * SECOND;
                }
                FINISH => {
                    let delay = if flags & CHANGED != 0 {
                        0
                    } else if !active {
                        90
                    } else {
                        match self.failures {
                            1 => 10,
                            2 => 20,
                            _ => 40,
                        }
                    };
                    self.next_probe = now + delay * SECOND;
                }
                ISSUE if now - self.last_test > 10 * SECOND => {
                    self.next_probe = now;
                }
                _ => {}
            }
            0
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn queue_and_reuse() {
            let mut s = Schedule::default();
            let now = 200 * SECOND;
            assert_eq!(s.update(REQUEST, now, 0, AUTO, DEEP, 0), QUEUE);
            assert_eq!(s.update(REQUEST, now, 0, AUTO, OPTIMIZE, QUEUED), 0);
            assert_eq!(s.update(REQUEST, now, 0, AUTO, RESTORE, 0), 0);
            assert_eq!(s.update(REQUEST, now, 0, IDLE, RESTORE, PINGING), QUEUE);
            assert_eq!(s.update(REQUEST, now, 0, IDLE, DEEP, STOPPING), 0);
            assert_eq!(
                s.update(REQUEST, now, now, IDLE, DEEP, ACTIVE | ENABLED),
                START | KEEP | REUSE
            );
            assert_eq!(
                s.update(REQUEST, now, now - 5 * SECOND, IDLE, DEEP, 0),
                START | CLOSE
            );
        }

        #[test]
        fn backoff_and_rate_limit() {
            let mut s = Schedule::default();
            let now = 200 * SECOND;
            for delay in [10, 20, 40] {
                s.update(PROBED, now, 0, AUTO, 5, FAILED);
                s.update(FINISH, now, 0, IDLE, 0, ACTIVE);
                assert_eq!(s.next_probe, now + delay * SECOND);
            }
            s.update(PROBED, now, 0, AUTO, 5, RESTRICTED);
            assert_eq!(s.failures, 0);
            assert_eq!(s.update(POLL, now, now, IDLE, 0, ENABLED | ACTIVE), 0);
            assert_eq!(s.update(REQUEST, now, 0, IDLE, OPTIMIZE, 0), START | BLOCK);
            assert_eq!(
                s.update(POLL, now + 300 * SECOND, now, IDLE, 0, ENABLED | ACTIVE),
                START
            );
        }

        #[test]
        fn idle_and_active_boundaries() {
            let mut s = Schedule::default();
            let now = 200 * SECOND;
            for i in 0..8 {
                assert_eq!(s.update(SNAPSHOT, now, 0, IDLE, 0, 0) != 0, i % 6 == 0);
            }
            assert_eq!(s.update(SNAPSHOT, now, 0, IDLE, 0, ACTIVE), START);
            s.update(FINISH, now, 0, IDLE, 0, 0);
            assert_eq!(s.update(POLL, now + 25 * SECOND, now, IDLE, 0, ENABLED), 0);
            assert_eq!(
                s.update(POLL, now + 26 * SECOND, now, IDLE, 0, ENABLED),
                CLOSE
            );
            assert_eq!(
                s.update(POLL, now + 27 * SECOND, now, IDLE, 0, ACTIVE | ENABLED),
                START
            );
            s.update(REQUEST, now, now, IDLE, AUTO, ENABLED | ACTIVE);
            s.update(FINISH, now, 0, IDLE, 0, ACTIVE);
            s.update(PINGED, now + SECOND, 0, IDLE, 5, FAILED);
            assert_eq!(s.next_probe, now + 10 * SECOND);
            assert_eq!(
                s.update(
                    POLL,
                    now + 5 * SECOND,
                    now,
                    IDLE,
                    0,
                    CONNECTED | ENABLED | ACTIVE
                ),
                0
            );
            assert_eq!(
                s.update(
                    POLL,
                    now + 6 * SECOND,
                    now,
                    IDLE,
                    0,
                    CONNECTED | ENABLED | ACTIVE
                ),
                QUICK
            );
        }
    }
}

pub fn interval(samples: &[ProbeSample], now: i64) -> i32 {
    if samples
        .iter()
        .rev()
        .filter(|s| s.flags & 2 != 0 && now - s.time < FRESH)
        .take(3)
        .count()
        < 3
    {
        5
    } else {
        10
    }
}
