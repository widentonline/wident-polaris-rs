//! The JSON that crosses between the parts of wident-polaris, as Rust types.
//!
//! - [`connector`]: what an application's connector sends to Polaris, and what its commands print
//!   for Polaris to read.
//! - [`dashboard`] and [`fleet`]: what Polaris's API answers the web and desktop dashboards.
//! - [`account`]: signing in to the web dashboard.
//!
//! Every side serializes and deserializes these same types, so none can drift apart. With the `ts`
//! feature, `cargo test -p wident-polaris-api --features ts` also writes the TypeScript twin of
//! each dashboard type into the dashboard's `src/api/types`.
//!
//! Times are Unix seconds and durations are milliseconds, so no side has to agree on a date format.

/// Marks each item as a type the dashboard reads, exported to TypeScript with the `ts` feature.
macro_rules! dashboard_types {
    ($($item:item)*) => {
        $(
            #[cfg_attr(
                feature = "ts",
                derive(ts_rs::TS),
                ts(export, export_to = "../../../apps/desktop/src/api/types/")
            )]
            $item
        )*
    };
}

pub mod account;
pub mod connector;
pub mod dashboard;
pub mod fleet;

pub use account::*;
pub use dashboard::*;
pub use fleet::*;
