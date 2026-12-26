#![forbid(unsafe_code)]
//! Local simulation only. Each Next authorizes at most one synchronous step.
//! The caller owns the session. Dropping it schedules no further work.
use legion_protocol::{ErrorCode, desktop::*};
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(Default)]
struct Clock {
    seconds: u32,
    result: Option<String>,
    format24: bool,
    previous: bool,
}
impl Clock {
    fn perform(&mut self, step: Step, r: &mut Report) {
        use Step::*;
        match step {
            LaunchClock => {}
            Enter65 => self.seconds = 65,
            Convert => {
                let (minutes, seconds) = (self.seconds / 60, self.seconds % 60);
                self.result = Some(if r.scenario == Scenario::BrokenClock {
                    format!("{minutes:02}:{seconds}")
                } else {
                    format!("{minutes:02}:{seconds:02}")
                });
            }
            ReadFormat => self.previous = self.format24,
            Set24h => {
                self.format24 = true;
                r.restore_pending = self.previous != self.format24;
            }
            Reopen => {
                *self = Self {
                    previous: self.previous,
                    format24: self.format24,
                    ..Default::default()
                };
            }
            Inspect => {
                r.observed = match r.scenario {
                    Scenario::Temporary24h => {
                        Some(if self.format24 { "24h" } else { "12h" }.into())
                    }
                    Scenario::Unreadable => None,
                    _ => self.result.clone(),
                };
            }
            Restore => {
                if self.format24 {
                    self.format24 = self.previous;
                }
                r.restore_pending = false;
            }
        }
        r.steps.push(step);
    }
}

pub struct Simulation {
    report: Report,
    clock: Clock,
    deadline: Instant,
}
impl Simulation {
    pub fn request(scenario: Scenario, limit: u8, seconds: u16) -> Result<Self, ErrorCode> {
        if !(1..=20).contains(&limit) || !(1..=120).contains(&seconds) {
            return Err(ErrorCode::InvalidRequest);
        }
        let report = Report {
            id: Uuid::new_v4(),
            scenario,
            state: State::Pending,
            limit,
            seconds,
            steps: vec![],
            observed: None,
            expected: if scenario == Scenario::Temporary24h {
                "24h"
            } else {
                "01:05"
            }
            .into(),
            restore_pending: false,
        };
        Ok(Self {
            report,
            clock: Clock::default(),
            deadline: Instant::now() + Duration::from_secs(seconds.into()),
        })
    }
    pub fn report(&self) -> Report {
        self.report.clone()
    }
    pub fn control(&mut self, id: Uuid, command: Control) -> Result<Report, ErrorCode> {
        use Control::*;
        use State::*;
        let r = &mut self.report;
        if r.id != id {
            return Err(ErrorCode::PermissionDenied);
        }
        if !matches!(r.state, Pending | Active | Paused) {
            return Err(ErrorCode::NotActive);
        }
        r.state = match (r.state, command) {
            (_, Stop) => Stopped,
            (Pending, Deny) => Denied,
            _ if Instant::now() >= self.deadline => Expired,
            (Pending, Allow) | (Paused, Resume) => Active,
            (Active, Pause) => Paused,
            (Active, Next) => {
                use Step::*;
                let scenario = r.scenario;
                let steps: &[Step] = if scenario == Scenario::Temporary24h {
                    &[LaunchClock, ReadFormat, Set24h, Reopen, Inspect, Restore]
                } else {
                    &[LaunchClock, Enter65, Convert, Inspect]
                };
                let index = r.steps.len();
                // Do not change a preference if restoration cannot fit.
                if index >= usize::from(r.limit)
                    || (steps[index] == Set24h && usize::from(r.limit) < steps.len())
                {
                    Exhausted
                } else if index > 0 && scenario == Scenario::LostFocus {
                    LostFocus
                } else if index > 0 && scenario == Scenario::Credentials {
                    NeedsUser
                } else {
                    self.clock.perform(steps[index], r);
                    if r.steps.len() < steps.len() {
                        Active
                    } else {
                        match &r.observed {
                            None => Unverified,
                            Some(v) if *v == r.expected => Passed,
                            _ => Failed,
                        }
                    }
                }
            }
            _ => return Err(ErrorCode::InvalidTransition),
        };
        Ok(self.report())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Control::*;
    #[test]
    fn denied_and_expired_never_touch_the_clock() {
        for expire in [false, true] {
            let mut s = Simulation::request(Scenario::Clock, 20, 120).unwrap();
            let id = s.report.id;
            if expire {
                s.deadline = Instant::now();
            }
            let r = s.control(id, if expire { Allow } else { Deny }).unwrap();
            assert_eq!(
                r.state,
                if expire {
                    State::Expired
                } else {
                    State::Denied
                }
            );
            assert!(s.control(id, Next).is_err());
            assert!(s.report.steps.is_empty());
        }
    }
    #[test]
    fn stop_does_not_run_cleanup_or_accept_late_actions() {
        let mut s = Simulation::request(Scenario::Temporary24h, 20, 120).unwrap();
        let id = s.report.id;
        for cmd in [Allow, Next, Next, Next, Pause] {
            s.control(id, cmd).unwrap();
        }
        assert!(s.control(id, Next).is_err());
        let r = s.control(id, Stop).unwrap();
        assert!(r.restore_pending);
        assert!(s.control(id, Resume).is_err());
        assert_eq!(s.report.steps.len(), 3);
    }
}
