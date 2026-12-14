//! Sends email over SMTP, which Laravel Rust leaves to the application: Polaris's notifications go
//! through the server most installs already have.

use laravel::mail::{Email, SentMessage, Transport};
use lettre::message::header::{ContentType, HeaderName, HeaderValue};
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::extension::ClientId;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use super::config::{Smtp, SmtpSecurity};

/// The mailer the `smtp` driver builds: one connection setup, reused for every email.
pub struct SmtpTransport {
    client: AsyncSmtpTransport<Tokio1Executor>,
}

impl SmtpTransport {
    /// A transport for the server in `config`.
    ///
    /// # Errors
    ///
    /// Fails when the host is not a name TLS can be checked against.
    pub fn new(config: &Smtp) -> laravel::Result<Self> {
        let mut builder = match config.security() {
            SmtpSecurity::Implicit => AsyncSmtpTransport::<Tokio1Executor>::relay(&config.host)?,
            SmtpSecurity::StartTls => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&config.host)?,
            SmtpSecurity::None => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&config.host),
        }
        .port(config.port);

        if let Some((username, password)) = config.credentials() {
            builder = builder.credentials(Credentials::new(username.to_owned(), password.to_owned()));
        }

        if let Some(domain) = config.ehlo_domain.as_deref().filter(|domain| !domain.is_empty()) {
            builder = builder.hello_name(ClientId::Domain(domain.to_owned()));
        }

        Ok(Self {
            client: builder.build(),
        })
    }
}

impl Transport for SmtpTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let message = message(email).await?;
        self.client.send(message).await?;

        Ok(SentMessage::new(email.id()))
    }
}

/// The email as a MIME message. Bcc stays in the envelope only: lettre never writes the header.
async fn message(email: &Email) -> laravel::Result<Message> {
    let mut builder = Message::builder()
        .from(mailbox(email.from())?)
        .subject(email.subject())
        .message_id(Some(format!("<{}@{}>", email.id(), domain(email.from().email()))));

    for address in email.reply_to() {
        builder = builder.reply_to(mailbox(address)?);
    }
    for address in email.to() {
        builder = builder.to(mailbox(address)?);
    }
    for address in email.cc() {
        builder = builder.cc(mailbox(address)?);
    }
    for address in email.bcc() {
        builder = builder.bcc(mailbox(address)?);
    }
    for (name, value) in email.headers() {
        builder = builder.raw_header(HeaderValue::new(
            HeaderName::new_from_ascii(name.clone())?,
            value.clone(),
        ));
    }

    let body = body(email);
    if email.attachments().is_empty() {
        return Ok(match body {
            Body::Single(part) => builder.singlepart(part)?,
            Body::Multi(part) => builder.multipart(part)?,
        });
    }

    let mut mixed = match body {
        Body::Single(part) => MultiPart::mixed().singlepart(part),
        Body::Multi(part) => MultiPart::mixed().multipart(part),
    };
    for attachment in email.attachments() {
        let content_type = ContentType::parse(attachment.mime_type())?;
        let file = match attachment.content_id() {
            Some(id) => Attachment::new_inline(id.to_owned()),
            None => Attachment::new(attachment.file_name().to_owned()),
        };
        mixed = mixed.singlepart(file.body(attachment.bytes().await?.to_vec(), content_type));
    }

    Ok(builder.multipart(mixed)?)
}

enum Body {
    Single(SinglePart),
    Multi(MultiPart),
}

/// Both versions when the email has both, so a client shows the one it can.
fn body(email: &Email) -> Body {
    match (email.text(), email.html()) {
        (Some(text), Some(html)) => Body::Multi(MultiPart::alternative_plain_html(text.to_owned(), html.to_owned())),
        (None, Some(html)) => Body::Single(SinglePart::html(html.to_owned())),
        (text, None) => Body::Single(SinglePart::plain(text.unwrap_or_default().to_owned())),
    }
}

fn mailbox(address: &laravel::mail::Address) -> laravel::Result<Mailbox> {
    Ok(Mailbox::new(
        address.name().map(str::to_owned),
        address.email().parse()?,
    ))
}

/// The part of an address after the `@`, for a message ID the receiving server can tell is ours.
fn domain(address: &str) -> &str {
    address.rsplit_once('@').map_or("localhost", |(_, domain)| domain)
}
