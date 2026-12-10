//! Signing in to the web dashboard.

use serde::{Deserialize, Serialize};

dashboard_types! {
    /// What the sign-in form sends.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Credentials {
        pub email: String,
        pub password: String,
        #[serde(default)]
        pub remember: bool,
    }

    /// The person signed in.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Me {
        pub name: String,
        pub email: String,
    }
}
