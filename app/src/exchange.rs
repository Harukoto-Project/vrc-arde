//! 交換の進め方。アバターは接触を伝えて光るだけなので、時間や条件はここで変えられる。
//! 時刻を引数で受け取り、外への働きかけは Effect として返す。

use std::time::{Duration, Instant};

/// 手を重ね続ける時間
pub const HOLD: Duration = Duration::from_millis(2000);
/// これより短い離れは無視する(接触は一瞬途切れることがある)
const GRACE: Duration = Duration::from_millis(200);
/// 成功・失敗の演出を出す時間
const RESULT: Duration = Duration::from_millis(1500);

/// 値は ARDE/Fx。unity/ARDE/Editor/ArdeExchangeFx.cs の Names の順と合わせる
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fx {
    Off = 0,
    Charging = 1,
    Success = 2,
    Error = 3,
    Waiting = 4,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Phase {
    #[default]
    Idle,
    Holding,
    Waiting,
    Result,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Effect {
    Fx(Fx),
    /// 相手と交換する。結果は同じ番号で finished に返す
    Request(u64),
    /// 待っている申し込みを取り消す
    Cancel,
}

#[derive(Default)]
pub struct Exchange {
    phase: Phase,
    touching: bool,
    /// 交換のあと、手を離すまで次を始めない
    blocked_until_release: bool,
    /// 取り消した申し込みの返事を無視するための番号
    attempt: u64,
    hold_at: Option<Instant>,
    release_at: Option<Instant>,
    idle_at: Option<Instant>,
}

impl Exchange {
    pub fn phase(&self) -> Phase {
        self.phase
    }

    fn enter(&mut self, phase: Phase, fx: Fx, out: &mut Vec<Effect>) {
        self.hold_at = None;
        self.release_at = None;
        self.idle_at = None;
        self.phase = phase;
        out.push(Effect::Fx(fx));
    }

    fn start(&mut self, out: &mut Vec<Effect>) {
        self.enter(Phase::Waiting, Fx::Waiting, out);
        self.blocked_until_release = true;
        self.attempt += 1;
        out.push(Effect::Request(self.attempt));
    }

    pub fn touch(&mut self, now: Instant, value: bool, out: &mut Vec<Effect>) {
        self.touching = value;
        self.release_at = None;
        if !value {
            self.release_at = Some(now + GRACE);
        } else if self.phase == Phase::Idle && !self.blocked_until_release {
            self.enter(Phase::Holding, Fx::Charging, out);
            self.hold_at = Some(now + HOLD);
        }
    }

    /// Expression Menu の「交換」。手を重ねずに申し込む
    pub fn confirm(&mut self, out: &mut Vec<Effect>) {
        if matches!(self.phase, Phase::Idle | Phase::Holding) {
            self.start(out);
        }
    }

    /// Expression Menu の「取り消し」やアバター変更
    pub fn reset(&mut self, out: &mut Vec<Effect>) {
        if self.phase == Phase::Waiting {
            self.attempt += 1;
            out.push(Effect::Cancel);
        }
        self.blocked_until_release = self.touching;
        self.enter(Phase::Idle, Fx::Off, out);
    }

    /// 返事を受け付けたら true(取り消した申し込みなら false)
    pub fn finished(&mut self, now: Instant, attempt: u64, ok: bool, out: &mut Vec<Effect>) -> bool {
        if attempt != self.attempt || self.phase != Phase::Waiting {
            return false;
        }
        self.enter(Phase::Result, if ok { Fx::Success } else { Fx::Error }, out);
        self.idle_at = Some(now + RESULT);
        true
    }

    /// 次に tick を呼ぶ時刻
    pub fn deadline(&self) -> Option<Instant> {
        [self.hold_at, self.release_at, self.idle_at].into_iter().flatten().min()
    }

    pub fn tick(&mut self, now: Instant, out: &mut Vec<Effect>) {
        let due = |at: Option<Instant>| at.is_some_and(|at| at <= now);
        if due(self.release_at) {
            self.release_at = None;
            self.blocked_until_release = false;
            if self.phase == Phase::Holding {
                self.enter(Phase::Idle, Fx::Off, out);
            }
        }
        if due(self.hold_at) {
            self.start(out);
        }
        if due(self.idle_at) {
            self.enter(Phase::Idle, Fx::Off, out);
            self.blocked_until_release = self.touching;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Session {
        exchange: Exchange,
        now: Instant,
        out: Vec<Effect>,
    }

    impl Session {
        fn new() -> Self {
            Session { exchange: Exchange::default(), now: Instant::now(), out: Vec::new() }
        }

        fn touch(&mut self, value: bool) {
            self.exchange.touch(self.now, value, &mut self.out);
        }

        fn wait(&mut self, ms: u64) {
            let end = self.now + Duration::from_millis(ms);
            while let Some(at) = self.exchange.deadline().filter(|at| *at <= end) {
                self.now = at;
                self.exchange.tick(at, &mut self.out);
            }
            self.now = end;
        }

        fn requests(&self) -> usize {
            self.out.iter().filter(|effect| matches!(effect, Effect::Request(_))).count()
        }
    }

    #[test]
    fn holding_two_seconds_exchanges_once_until_released() {
        let mut s = Session::new();
        s.touch(true);
        s.wait(2000);
        assert!(s.exchange.finished(s.now, 1, true, &mut s.out));
        assert_eq!(s.out, [Effect::Fx(Fx::Charging), Effect::Fx(Fx::Waiting), Effect::Request(1), Effect::Fx(Fx::Success)]);
        s.wait(1500);
        s.touch(true);
        s.wait(3000);
        assert_eq!(s.requests(), 1);
        s.touch(false);
        s.wait(200);
        s.touch(true);
        s.wait(2000);
        assert_eq!(s.requests(), 2);
    }

    #[test]
    fn letting_go_restarts_but_a_brief_gap_is_ignored() {
        let mut s = Session::new();
        s.touch(true);
        s.wait(1000);
        s.touch(false);
        s.wait(200);
        assert_eq!(s.out.last(), Some(&Effect::Fx(Fx::Off)));
        s.touch(true);
        s.wait(1000);
        s.touch(false);
        s.wait(100);
        s.touch(true);
        s.wait(900);
        assert_eq!(s.requests(), 1);
    }

    #[test]
    fn a_cancelled_request_is_ignored() {
        let mut s = Session::new();
        s.exchange.confirm(&mut s.out);
        s.exchange.reset(&mut s.out);
        assert!(!s.exchange.finished(s.now, 1, false, &mut s.out));
        assert_eq!(s.out, [Effect::Fx(Fx::Waiting), Effect::Request(1), Effect::Cancel, Effect::Fx(Fx::Off)]);
    }
}
