//! Tells the people who run the server when an application needs a look: a job that waited past
//! its limit, an application that does not answer, workers that keep exiting. By email and on
//! Slack, as Horizon's long-wait notifications, and again once the problem is gone.

mod alert;
mod notifier;
mod recipient;

pub use alert::Alert;
pub use notifier::{Notifier, check, notify};
pub use recipient::Recipient;
