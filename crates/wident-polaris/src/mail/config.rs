use laravel::config::Section;

/// The SMTP server the `smtp` mailer sends through, under the variables a Laravel PHP app reads,
/// so the `.env` of the Laravel apps on the server works for Polaris too.
///
/// Laravel Rust ships no SMTP transport; [`super::SmtpTransport`] is Polaris's.
#[derive(Debug, Clone, Section)]
pub struct Smtp {
    #[env("MAIL_HOST", default = "127.0.0.1")]
    pub host: String,

    #[env("MAIL_PORT", default = 2525)]
    pub port: u16,

    #[env("MAIL_USERNAME")]
    pub username: Option<String>,

    #[env("MAIL_PASSWORD")]
    pub password: Option<String>,

    /// `tls` upgrades the connection with STARTTLS (port 587), `ssl` opens it encrypted (465).
    /// Anything else, or nothing, sends in the clear: only for a local catcher such as Mailpit.
    #[env("MAIL_ENCRYPTION")]
    pub encryption: Option<String>,

    /// Laravel 11's spelling of the same choice: `smtps` opens the connection encrypted.
    #[env("MAIL_SCHEME")]
    pub scheme: Option<String>,

    /// The name the client greets the server with. The machine's host name when unset.
    #[env("MAIL_EHLO_DOMAIN")]
    pub ehlo_domain: Option<String>,
}

/// How the connection to the SMTP server is secured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpSecurity {
    /// Opened encrypted, as on port 465.
    Implicit,
    /// Opened in the clear and upgraded with STARTTLS before anything is sent, as on port 587.
    StartTls,
    /// Never encrypted.
    None,
}

impl Smtp {
    /// The connection's security, from `MAIL_SCHEME` first and `MAIL_ENCRYPTION` after it.
    pub fn security(&self) -> SmtpSecurity {
        if present(self.scheme.as_deref()).is_some_and(|scheme| scheme.eq_ignore_ascii_case("smtps")) {
            return SmtpSecurity::Implicit;
        }

        match present(self.encryption.as_deref())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("ssl" | "smtps") => SmtpSecurity::Implicit,
            Some("tls" | "starttls") => SmtpSecurity::StartTls,
            _ => SmtpSecurity::None,
        }
    }

    /// The user name and password, when both are set.
    pub fn credentials(&self) -> Option<(&str, &str)> {
        Some((present(self.username.as_deref())?, present(self.password.as_deref())?))
    }
}

/// A value PHP's `.env` would read as set: not empty, and not the word `null` it writes for none.
fn present(value: Option<&str>) -> Option<&str> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("null"))
}
