//! Email: quotes go out through the shop's mail server (Gmail: an app
//! password of the invoicing account). The password is kept in Windows
//! Credential Manager on each computer, never on the job server.

use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use eframe::egui;
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Address, Message, SmtpTransport, Transport};

const SERVICE: &str = "Uji-Bridge email";

/// The mail account of the shop (from the shop settings).
#[derive(Debug, Clone)]
pub struct Account {
    /// The address, also the user name, for example invoicing@….
    pub from: String,
    pub name: String,
    pub host: String,
    pub port: u16,
}

pub struct Outgoing {
    /// One address or more, with commas.
    pub to: String,
    pub subject: String,
    pub body: String,
    /// File name and bytes of a PDF.
    pub attachment: Option<(String, Vec<u8>)>,
}

fn entry(from: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(SERVICE, from.trim()).ok()
}

/// The password of `from` on this computer.
pub fn password(from: &str) -> Option<String> {
    if cfg!(test) || from.trim().is_empty() {
        return None;
    }
    entry(from)?.get_password().ok()
}

pub fn set_password(from: &str, password: &str) -> Result<(), String> {
    let e = entry(from).ok_or("the email address is not correct")?;
    // Gmail shows app passwords in groups of 4 letters; the spaces are not part of it.
    let p: String = password.chars().filter(|c| !c.is_whitespace()).collect();
    e.set_password(&p).map_err(|e| e.to_string())
}

pub fn clear_password(from: &str) {
    if let Some(e) = entry(from) {
        let _ = e.delete_credential();
    }
}

/// The addresses of a "to" field (commas or semicolons between them).
pub fn addresses(to: &str) -> Result<Vec<Address>, String> {
    let list: Vec<&str> = to
        .split([',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if list.is_empty() {
        return Err("type the email address of the customer".into());
    }
    list.iter()
        .map(|a| {
            a.parse::<Address>()
                .map_err(|_| format!("\"{a}\" is not an email address"))
        })
        .collect()
}

/// Sends a message now (it waits for the server; use [`send_in_background`]
/// from the window).
pub fn send(account: &Account, password: &str, m: &Outgoing) -> Result<(), String> {
    let from_addr: Address = account.from.trim().parse().map_err(|_| {
        format!(
            "\"{}\" is not an email address (Shop Settings, Email)",
            account.from.trim()
        )
    })?;
    let name = account.name.trim();
    let from = Mailbox::new(
        (!name.is_empty()).then(|| name.to_string()),
        from_addr.clone(),
    );
    let mut b = Message::builder()
        .from(from.clone())
        .reply_to(from)
        .subject(m.subject.trim());
    for a in addresses(&m.to)? {
        b = b.to(Mailbox::new(None, a));
    }
    let text = SinglePart::plain(m.body.clone());
    let msg = match &m.attachment {
        Some((file, bytes)) => {
            let pdf = ContentType::parse("application/pdf").map_err(|e| e.to_string())?;
            b.multipart(
                MultiPart::mixed()
                    .singlepart(text)
                    .singlepart(Attachment::new(file.clone()).body(bytes.clone(), pdf)),
            )
        }
        None => b.singlepart(text),
    }
    .map_err(|e| e.to_string())?;
    let host = account.host.trim();
    let builder = if account.port == 465 {
        SmtpTransport::relay(host)
    } else {
        SmtpTransport::starttls_relay(host)
    }
    .map_err(|e| e.to_string())?;
    let mailer = builder
        .port(account.port)
        .credentials(Credentials::new(
            from_addr.to_string(),
            password.to_string(),
        ))
        .timeout(Some(Duration::from_secs(30)))
        .build();
    mailer.send(&msg).map(|_| ()).map_err(|e| {
        let t = e.to_string();
        if t.contains("535") || t.to_lowercase().contains("credentials") {
            "the mail server did not accept the password. For Gmail, use an app password (Shop Settings, Email).".into()
        } else {
            t
        }
    })
}

/// Sends on a thread of its own; the result comes on the receiver.
pub fn send_in_background(
    account: Account,
    m: Outgoing,
    ctx: egui::Context,
) -> Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = match password(&account.from) {
            Some(p) => send(&account, &p, &m),
            None => {
                Err("no email password is saved on this computer (Shop Settings, Email)".into())
            }
        };
        let _ = tx.send(r);
        ctx.request_repaint();
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_fields() {
        assert_eq!(addresses("a@x.com, b@y.org; ").unwrap().len(), 2);
        assert!(addresses("").is_err());
        assert!(
            addresses("not an address")
                .unwrap_err()
                .contains("not an email")
        );
    }
}
