//! One state per session, merged from the signals a harness gives us: hook/notify events where the
//! harness offers them, plus terminal activity as a fallback. Pure logic, no I/O.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Output silence after a submitted prompt that we read as "waiting for the user" when the harness
/// cannot tell us (Codex approvals). A heuristic: spinners keep output flowing while it works.
const QUIET: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Running, nothing submitted yet.
    Idle,
    Working,
    /// Blocked on a permission, question or choice.
    NeedsYou,
    /// Finished a turn; ready for the next prompt.
    Done,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookKind {
    PromptSubmitted,
    NeedsInput,
    ToolFinished,
    TurnComplete,
    SubagentStart,
    SubagentStop,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubAgent {
    pub id: String,
    pub kind: String,
    pub started: Instant,
}

#[derive(Debug)]
pub struct Status {
    pub state: State,
    pub since: Instant,
    pub subagents: Vec<SubAgent>,
    pub exit_code: Option<i32>,
    /// Harness has no "needs input" signal, so quiet output after a prompt means waiting.
    guess_waiting: bool,
    last_output: Option<Instant>,
    submitted: Option<Instant>,
}

impl Status {
    pub fn new(now: Instant, guess_waiting: bool) -> Self {
        Self {
            state: State::Idle,
            since: now,
            subagents: Vec::new(),
            exit_code: None,
            guess_waiting,
            last_output: None,
            submitted: None,
        }
    }

    fn set(&mut self, state: State, now: Instant) {
        if self.state != state {
            self.state = state;
            self.since = now;
        }
    }

    pub fn hook(&mut self, kind: HookKind, agent: Option<(String, String)>, now: Instant) {
        if self.state == State::Stopped {
            return;
        }
        match kind {
            HookKind::PromptSubmitted => self.set(State::Working, now),
            HookKind::NeedsInput => self.set(State::NeedsYou, now),
            HookKind::ToolFinished if self.state == State::NeedsYou => {
                self.set(State::Working, now)
            }
            HookKind::ToolFinished => {}
            HookKind::TurnComplete => {
                self.subagents.clear();
                self.submitted = None;
                self.set(State::Done, now);
            }
            HookKind::SubagentStart => {
                if let Some((id, kind)) =
                    agent.filter(|(id, _)| !self.subagents.iter().any(|a| &a.id == id))
                {
                    self.subagents.push(SubAgent {
                        id,
                        kind,
                        started: now,
                    });
                }
            }
            HookKind::SubagentStop => {
                if let Some((id, _)) = agent {
                    self.subagents.retain(|a| a.id != id);
                }
            }
        }
    }

    pub fn output(&mut self, now: Instant) {
        self.last_output = Some(now);
    }

    /// The user pressed Enter in the terminal.
    pub fn enter(&mut self, now: Instant) {
        if self.guess_waiting && self.state != State::Stopped {
            self.submitted = Some(now);
            self.last_output = Some(now);
            self.set(State::Working, now);
        }
    }

    pub fn tick(&mut self, now: Instant) {
        if !self.guess_waiting || self.state != State::Working {
            return;
        }
        let quiet_since = self.last_output.max(self.submitted);
        if quiet_since.is_some_and(|at| now.duration_since(at) >= QUIET) {
            self.set(State::NeedsYou, now);
        }
    }

    pub fn exited(&mut self, code: i32, now: Instant) {
        self.exit_code = Some(code);
        self.subagents.clear();
        self.set(State::Stopped, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(base: Instant, n: u64) -> Instant {
        base + Duration::from_secs(n)
    }

    #[test]
    fn hook_driven_turn_goes_working_blocked_working_done() {
        let t = Instant::now();
        let mut s = Status::new(t, false);
        assert_eq!(s.state, State::Idle);
        s.hook(HookKind::PromptSubmitted, None, t);
        assert_eq!(s.state, State::Working);
        s.hook(HookKind::NeedsInput, None, t);
        assert_eq!(s.state, State::NeedsYou);
        s.hook(HookKind::ToolFinished, None, t);
        assert_eq!(s.state, State::Working);
        s.hook(HookKind::TurnComplete, None, t);
        assert_eq!(s.state, State::Done);
    }

    #[test]
    fn tool_finishing_does_not_leave_done() {
        let t = Instant::now();
        let mut s = Status::new(t, false);
        s.hook(HookKind::TurnComplete, None, t);
        s.hook(HookKind::ToolFinished, None, t);
        assert_eq!(s.state, State::Done);
    }

    #[test]
    fn hook_harness_never_guesses_from_silence() {
        let t = Instant::now();
        let mut s = Status::new(t, false);
        s.hook(HookKind::PromptSubmitted, None, t);
        s.tick(secs(t, 60));
        assert_eq!(s.state, State::Working);
    }

    #[test]
    fn subagents_are_tracked_once_and_cleared_when_the_turn_ends() {
        let t = Instant::now();
        let mut s = Status::new(t, false);
        let agent = || Some(("a1".to_string(), "general-purpose".to_string()));
        s.hook(HookKind::SubagentStart, agent(), t);
        s.hook(HookKind::SubagentStart, agent(), t);
        assert_eq!(s.subagents.len(), 1);
        s.hook(HookKind::SubagentStop, agent(), t);
        assert!(s.subagents.is_empty());
        s.hook(HookKind::SubagentStart, agent(), t);
        s.hook(HookKind::TurnComplete, None, t);
        assert!(s.subagents.is_empty());
    }

    #[test]
    fn silent_terminal_after_a_prompt_reads_as_needs_you_for_guessing_harnesses() {
        let t = Instant::now();
        let mut s = Status::new(t, true);
        s.enter(t);
        assert_eq!(s.state, State::Working);
        s.output(secs(t, 1));
        s.tick(secs(t, 3));
        assert_eq!(s.state, State::Working, "output 2s ago is still activity");
        s.tick(secs(t, 6));
        assert_eq!(s.state, State::NeedsYou);
        s.enter(secs(t, 7));
        assert_eq!(s.state, State::Working);
        s.hook(HookKind::TurnComplete, None, secs(t, 8));
        assert_eq!(s.state, State::Done);
        s.tick(secs(t, 60));
        assert_eq!(s.state, State::Done);
    }

    #[test]
    fn stopped_is_final() {
        let t = Instant::now();
        let mut s = Status::new(t, true);
        s.exited(3, t);
        s.hook(HookKind::PromptSubmitted, None, t);
        s.enter(t);
        assert_eq!((s.state, s.exit_code), (State::Stopped, Some(3)));
    }
}
