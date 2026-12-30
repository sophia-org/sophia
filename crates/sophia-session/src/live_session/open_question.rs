//! Session's open question on the screens. It is answered only while every
//! screen shows it, and losing one cancels it.
use super::*;
use crate::operator::OperatorDisplay;
use crate::session_question::{Choice, SessionQuestion};
use sophia_backend_live::{LiveSessionNotice, SessionNoticeCoverage};

pub(super) struct OpenQuestion {
    pub(super) question: SessionQuestion,
    /// The logical place of each screen, for clicks.
    pub(super) screens: Vec<Rect>,
    drawn: Choice,
    notice: LiveSessionNotice,
    /// From when every screen showed this notice.
    coverage: Option<SessionNoticeCoverage>,
}

impl OpenQuestion {
    pub(super) fn open(
        screen: &mut dyn OperatorDisplay,
        question: SessionQuestion,
        screens: Vec<Rect>,
    ) -> std::io::Result<Self> {
        let notice = draw(screen, &question)?;
        Ok(Self {
            drawn: question.chosen(),
            question,
            screens,
            notice,
            coverage: None,
        })
    }

    /// One turn, which never waits. The answer, once there is one.
    pub(super) fn turn(
        &mut self,
        screen: &mut dyn OperatorDisplay,
        now: Instant,
    ) -> Option<Choice> {
        if self.lost() {
            return Some(Choice::Cancel);
        }
        if self.drawn != self.question.chosen() {
            let Ok(notice) = draw(screen, &self.question) else {
                return Some(Choice::Cancel);
            };
            self.drawn = self.question.chosen();
            self.notice = notice;
            self.coverage = None;
        }
        let shown = screen
            .presented()
            .filter(|shown| shown.confirms(&self.notice));
        let current = shown.is_some();
        if let Some(shown) = shown
            && self.coverage.is_none()
        {
            self.coverage = Some(shown.track());
            self.question.presented();
        }
        if self.lost() {
            return Some(Choice::Cancel);
        }
        self.question.answer(current, now)
    }

    fn lost(&self) -> bool {
        self.coverage
            .as_ref()
            .is_some_and(SessionNoticeCoverage::lost)
    }
}

fn draw(
    screen: &mut dyn OperatorDisplay,
    question: &SessionQuestion,
) -> std::io::Result<LiveSessionNotice> {
    let notice = question
        .notice()
        .ok_or_else(|| std::io::Error::other("the question cannot be drawn"))?;
    screen.set_notice(Some(notice.clone()))?;
    Ok(notice)
}
