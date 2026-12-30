mod job;
mod panel;
mod rows;
mod timing;

pub use panel::WorkPanel;

#[cfg(test)]
#[path = "work_card_tests.rs"]
pub(super) mod tests;
