//! The `smtp` mailer Polaris sends its notifications through, beside the framework's own
//! (`log`, `resend`, `ses`).

mod config;
mod smtp;

pub use config::Smtp;
pub use smtp::SmtpTransport;
