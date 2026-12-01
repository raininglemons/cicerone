use rune::Waker;

use crate::process::Cicerone;
use crate::schema::DoctorReport;

#[derive(Default)]
pub struct Setup {
    pub report: Option<DoctorReport>,
}

impl Setup {
    pub fn check(&mut self, _cicerone: &Cicerone, _waker: &Waker) {}

    pub fn poll(&mut self) -> bool {
        false
    }

    /// None until the first check answers; a check again keeps the last verdict until it answers.
    pub fn ready(&self) -> Option<bool> {
        self.report.as_ref().map(|report| report.ready)
    }
}
