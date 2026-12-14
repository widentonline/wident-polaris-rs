use laravel::mail::Address;
use laravel::notification::{ReceivesMail, ReceivesSlack};
use laravel::slack::Route;

use crate::config::PolarisConfig;

/// Someone who gets Polaris's notifications: an email address or a Slack webhook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recipient {
    Mail(String),
    Slack(String),
}

impl Recipient {
    /// The recipients `POLARIS_NOTIFY_MAIL` and `POLARIS_NOTIFY_SLACK` name.
    pub fn configured(config: &PolarisConfig) -> Vec<Self> {
        config
            .notify_mail()
            .into_iter()
            .map(Self::Mail)
            .chain(config.notify_slack().map(|url| Self::Slack(url.to_owned())))
            .collect()
    }
}

impl ReceivesMail for Recipient {
    fn mail_address(&self) -> Option<Address> {
        match self {
            Self::Mail(address) => Some(Address::new(address)),
            Self::Slack(_) => None,
        }
    }
}

impl ReceivesSlack for Recipient {
    fn slack_route(&self) -> Option<Route> {
        match self {
            Self::Slack(url) => Some(Route::webhook(url.clone())),
            Self::Mail(_) => None,
        }
    }
}
