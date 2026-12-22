use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use dartel_config::Scope;
use dartel_control::{Reach, Request};

use super::Entry;

pub struct Tabs {
    entries: Vec<Entry>,
    next: u64,
}

pub struct Admitted(Request);

#[derive(Clone)]
pub struct Gate(Arc<AtomicU8>);

fn shows(scope: Scope, opened: bool) -> bool {
    opened || scope != Scope::Opened
}

fn judge(
    scope: Scope,
    reach: Reach,
    opened: impl FnOnce(u64) -> Result<bool, String>,
) -> Result<(), String> {
    match (scope, reach) {
        (Scope::Every, _)
        | (Scope::Read, Reach::Tabs | Reach::Read(_))
        | (Scope::Opened, Reach::Tabs | Reach::Open) => Ok(()),
        (Scope::Read, Reach::Change(_) | Reach::Open) => Err(
            "the setting control.scope is \"read\", which refuses commands that open or change a tab"
                .to_owned(),
        ),
        (Scope::Opened, Reach::Read(id) | Reach::Change(id)) => {
            if opened(id)? {
                Ok(())
            } else {
                Err(format!(
                    "the setting control.scope is \"opened\", and tab {id} was not opened through the control socket"
                ))
            }
        }
    }
}

impl Tabs {
    pub fn new(entries: Vec<Entry>, next: u64) -> Tabs {
        Tabs { entries, next }
    }

    pub fn entry(self, id: u64) -> Result<Entry, u64> {
        self.entries
            .into_iter()
            .find(|entry| entry.handle.id() == id && !entry.handle.closing())
            .ok_or(self.next)
    }
}

impl Admitted {
    pub fn request(self) -> Request {
        self.0
    }
}

impl Gate {
    pub fn new(scope: Scope) -> Gate {
        Gate(Arc::new(AtomicU8::new(scope as u8)))
    }

    pub fn set(&self, scope: Scope) {
        self.0.store(scope as u8, Ordering::Release);
    }

    fn scope(&self) -> Scope {
        Scope::ALL[usize::from(self.0.load(Ordering::Acquire))]
    }

    pub fn admit(
        &self,
        request: Request,
        opened: impl FnOnce(u64) -> Result<bool, String>,
    ) -> Result<Admitted, String> {
        judge(self.scope(), request.reach(), opened)?;
        Ok(Admitted(request))
    }

    pub fn entries(&self, tabs: Tabs) -> Vec<Entry> {
        let scope = self.scope();
        let mut entries = tabs.entries;
        entries.retain(|entry| shows(scope, entry.handle.opened()));
        entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REACHES: [Reach; 4] = [Reach::Tabs, Reach::Read(3), Reach::Change(3), Reach::Open];

    fn allowed(scope: Scope, opened: bool) -> [bool; 4] {
        REACHES.map(|reach| judge(scope, reach, |_| Ok(opened)).is_ok())
    }

    #[test]
    fn scope_all_admits_every_request() {
        assert_eq!(allowed(Scope::Every, false), [true; 4]);
    }

    #[test]
    fn scope_all_asks_for_no_tab() {
        for reach in REACHES {
            assert_eq!(
                judge(Scope::Every, reach, |_| Err("asked".to_owned())),
                Ok(())
            );
        }
    }

    #[test]
    fn scope_read_admits_only_requests_that_read() {
        for opened in [false, true] {
            assert_eq!(allowed(Scope::Read, opened), [true, true, false, false]);
        }
    }

    #[test]
    fn scope_opened_admits_every_request_for_a_tab_opened_through_the_socket() {
        assert_eq!(allowed(Scope::Opened, true), [true; 4]);
    }

    #[test]
    fn scope_opened_refuses_another_tab() {
        assert_eq!(allowed(Scope::Opened, false), [true, false, false, true]);
    }

    #[test]
    fn scope_opened_asks_for_the_tab_that_the_request_names() {
        for reach in [Reach::Read(7), Reach::Change(7)] {
            assert_eq!(judge(Scope::Opened, reach, |id| Ok(id == 7)), Ok(()));
        }
    }

    #[test]
    fn missing_tab_is_named_by_its_own_message() {
        assert_eq!(
            judge(Scope::Opened, Reach::Read(3), |_| Err(
                "tab 3 is closed".to_owned()
            )),
            Err("tab 3 is closed".to_owned())
        );
    }

    #[test]
    fn refusal_of_the_scope_read_names_the_setting() {
        assert_eq!(
            judge(Scope::Read, Reach::Open, |_| Ok(true)),
            Err(
                "the setting control.scope is \"read\", which refuses commands that open or change a tab"
                    .to_owned()
            )
        );
    }

    #[test]
    fn refusal_of_the_scope_opened_names_the_setting_and_the_tab() {
        assert_eq!(
            judge(Scope::Opened, Reach::Change(3), |_| Ok(false)),
            Err(
                "the setting control.scope is \"opened\", and tab 3 was not opened through the control socket"
                    .to_owned()
            )
        );
    }

    #[test]
    fn list_shows_only_opened_tabs_while_the_scope_is_opened() {
        assert_eq!(
            Scope::ALL.map(|scope| [shows(scope, false), shows(scope, true)]),
            [[true, true], [false, true], [true, true]]
        );
    }

    #[test]
    fn gate_judges_by_the_scope_it_was_set_to_last() {
        let gate = Gate::new(Scope::Every);
        let link = gate.clone();
        assert!(link.admit(Request::Close { id: 3 }, |_| Ok(false)).is_ok());
        gate.set(Scope::Read);
        assert!(link.admit(Request::Close { id: 3 }, |_| Ok(false)).is_err());
    }

    #[test]
    fn admitted_request_is_the_request_that_came_in() {
        let request = Request::Focus { id: 3 };
        assert_eq!(
            Gate::new(Scope::Every)
                .admit(request.clone(), |_| Ok(false))
                .map(Admitted::request),
            Ok(request)
        );
    }
}
