//! PayPal invoices through the PayPal REST API (Invoicing v2).
//!
//! The shop makes a REST app once at developer.paypal.com (Apps &
//! Credentials). Its Client ID is in the shop settings on the job server;
//! its secret is in Windows Credential Manager on each computer, never on
//! the server.
//!
//! PayPal emails the invoice with a Pay button and keeps the payments.
//! Uji-Bridge reads the invoice again to see what is paid
//! ([`Client::fetch`] and [`merge`]). Payments taken in the shop are
//! recorded at PayPal too, so both always agree.

use std::time::{Duration, Instant};

use chrono::{Days, Local, NaiveDate, Utc};
use serde_json::{Value, json};
use shop_job::invoice::{InvoiceLine, PayMethod, PayPalLink};
use shop_job::quote::{ShopSettings, number};
use shop_job::{Customer, Invoice, Payment};

const SERVICE: &str = "Uji-Bridge PayPal";
pub const LIVE: &str = "https://api-m.paypal.com";
pub const SANDBOX: &str = "https://api-m.sandbox.paypal.com";

// ---------- the secret on this computer ----------

fn entry(client_id: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(SERVICE, client_id.trim()).ok()
}

/// The secret of the PayPal app on this computer.
pub fn secret(client_id: &str) -> Option<String> {
    if cfg!(test) || client_id.trim().is_empty() {
        return None;
    }
    entry(client_id)?.get_password().ok()
}

pub fn set_secret(client_id: &str, secret: &str) -> Result<(), String> {
    let e = entry(client_id).ok_or("type the Client ID first")?;
    e.set_password(secret.trim()).map_err(|e| e.to_string())
}

pub fn clear_secret(client_id: &str) {
    if let Some(e) = entry(client_id) {
        let _ = e.delete_credential();
    }
}

/// The address of the API for the shop settings (live or sandbox).
pub fn base_url(shop: &ShopSettings) -> &'static str {
    if shop.paypal_live { LIVE } else { SANDBOX }
}

/// The shop can use PayPal on this computer: a Client ID and its secret.
pub fn ready(shop: &ShopSettings) -> bool {
    !shop.paypal_client_id.trim().is_empty() && secret(&shop.paypal_client_id).is_some()
}

/// A client for the shop settings, with the secret of this computer.
pub fn client_for(shop: &ShopSettings) -> Result<Client, String> {
    let id = shop.paypal_client_id.trim();
    if id.is_empty() {
        return Err("PayPal is not set up: Shop Settings, PayPal".into());
    }
    let secret = secret(id)
        .ok_or("the PayPal secret is not saved on this computer (Shop Settings, PayPal)")?;
    Ok(Client::new(base_url(shop), id, &secret))
}

// ---------- the client ----------

pub struct Client {
    agent: ureq::Agent,
    base: String,
    id: String,
    secret: String,
    token: Option<(String, Instant)>,
    sandbox: bool,
}

/// What PayPal says about an invoice.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Remote {
    /// `SENT`, `PAID`, `PARTIALLY_PAID`, `CANCELLED`…
    pub status: String,
    pub payer_url: String,
    pub invoicer_url: String,
    pub total: f64,
    /// Payments, and refunds with a negative amount.
    pub payments: Vec<Payment>,
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The message of a PayPal error answer, in a few words.
fn error_text(status: u16, body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let mut parts = Vec::new();
    if let Some(m) = v["message"].as_str().or(v["error_description"].as_str()) {
        parts.push(m.to_string());
    }
    if let Some(details) = v["details"].as_array() {
        for d in details {
            let field = d["field"].as_str().unwrap_or("");
            let text = d["description"]
                .as_str()
                .or(d["issue"].as_str())
                .unwrap_or("");
            if !text.is_empty() {
                parts.push(if field.is_empty() {
                    text.to_string()
                } else {
                    format!("{field}: {text}")
                });
            }
        }
    }
    match status {
        401 => {
            "PayPal did not accept the Client ID and secret. Check them in Shop Settings, PayPal \
                (and that Sandbox or Live is right for them)."
                .into()
        }
        _ if parts.is_empty() => format!("PayPal answered {status}"),
        _ => format!("PayPal: {}", parts.join("; ")),
    }
}

fn money(v: f64) -> Value {
    json!({ "currency_code": "USD", "value": format!("{v:.2}") })
}

fn value_of(v: &Value) -> f64 {
    v["value"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0)
}

impl Client {
    pub fn new(base: &str, id: &str, secret: &str) -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .build();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(40)))
            .build()
            .into();
        Client {
            agent,
            base: base.trim_end_matches('/').to_string(),
            id: id.trim().to_string(),
            secret: secret.trim().to_string(),
            token: None,
            sandbox: base != LIVE,
        }
    }

    /// An access token (kept until a minute before it ends).
    fn token(&mut self) -> Result<String, String> {
        if let Some((t, until)) = &self.token
            && Instant::now() < *until
        {
            return Ok(t.clone());
        }
        let auth = base64(format!("{}:{}", self.id, self.secret).as_bytes());
        let mut r = self
            .agent
            .post(format!("{}/v1/oauth2/token", self.base))
            .header("Authorization", format!("Basic {auth}"))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("Accept", "application/json")
            .send("grant_type=client_credentials")
            .map_err(|e| format!("PayPal cannot be reached: {e}"))?;
        let status = r.status().as_u16();
        let body = r.body_mut().read_to_string().unwrap_or_default();
        if status != 200 {
            return Err(error_text(status, &body));
        }
        let v: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        let t = v["access_token"]
            .as_str()
            .ok_or("PayPal gave no access token")?
            .to_string();
        let secs = v["expires_in"].as_u64().unwrap_or(300).saturating_sub(60);
        self.token = Some((t.clone(), Instant::now() + Duration::from_secs(secs)));
        Ok(t)
    }

    /// A call to the API. `body` None: no body.
    fn call(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
        let token = self.token()?;
        let url = format!("{}{path}", self.base);
        let auth = format!("Bearer {token}");
        let r = match (method, body) {
            ("GET", _) => self.agent.get(&url).header("Authorization", &auth).call(),
            ("DELETE", _) => self
                .agent
                .delete(&url)
                .header("Authorization", &auth)
                .call(),
            (_, b) => {
                let req = self
                    .agent
                    .post(&url)
                    .header("Authorization", &auth)
                    .header("Content-Type", "application/json")
                    .header("Prefer", "return=representation");
                match b {
                    Some(b) => req.send(b.to_string()),
                    None => req.send("{}"),
                }
            }
        };
        let mut r = r.map_err(|e| format!("PayPal cannot be reached: {e}"))?;
        let status = r.status().as_u16();
        let text = r.body_mut().read_to_string().unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(error_text(status, &text));
        }
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|e| format!("PayPal answer: {e}"))
    }

    /// Checks the Client ID and the secret.
    pub fn test(&mut self) -> Result<(), String> {
        self.token().map(|_| ())
    }

    /// Makes the invoice at PayPal as a draft. Returns the link.
    pub fn create(&mut self, body: &Value) -> Result<PayPalLink, String> {
        let v = self.call("POST", "/v2/invoicing/invoices", Some(body))?;
        // The invoice, or a link to it (without "return=representation").
        let id = v["id"]
            .as_str()
            .map(str::to_string)
            .or_else(|| {
                v["href"]
                    .as_str()
                    .and_then(|h| h.rsplit('/').next())
                    .map(str::to_string)
            })
            .filter(|s| !s.is_empty())
            .ok_or("PayPal made the invoice but gave no id")?;
        Ok(PayPalLink {
            id,
            sandbox: self.sandbox,
            status: v["status"].as_str().unwrap_or("DRAFT").to_string(),
            ..Default::default()
        })
    }

    /// PayPal emails the invoice to the customer (and a copy to the shop).
    pub fn send(&mut self, id: &str, subject: &str, note: &str) -> Result<(), String> {
        let mut b = json!({ "send_to_invoicer": true, "send_to_recipient": true });
        if !subject.trim().is_empty() {
            b["subject"] = json!(subject.trim());
        }
        if !note.trim().is_empty() {
            b["note"] = json!(note.trim());
        }
        self.call(
            "POST",
            &format!("/v2/invoicing/invoices/{id}/send"),
            Some(&b),
        )
        .map(|_| ())
    }

    pub fn fetch(&mut self, id: &str) -> Result<Remote, String> {
        let v = self.call("GET", &format!("/v2/invoicing/invoices/{id}"), None)?;
        Ok(parse_remote(&v))
    }

    /// Records a payment taken in the shop. Returns its PayPal id.
    pub fn record_payment(&mut self, id: &str, p: &Payment) -> Result<String, String> {
        let date = p.date.unwrap_or_else(|| Local::now().date_naive());
        let mut b = json!({
            "method": p.method.api_name(),
            "payment_date": date.format("%Y-%m-%d").to_string(),
            "amount": money(p.amount),
        });
        if !p.note.trim().is_empty() {
            b["note"] = json!(p.note.trim());
        }
        let v = self.call(
            "POST",
            &format!("/v2/invoicing/invoices/{id}/payments"),
            Some(&b),
        )?;
        Ok(v["payment_id"].as_str().unwrap_or("").to_string())
    }

    /// Cancels a sent invoice (PayPal tells the customer).
    pub fn cancel(&mut self, id: &str) -> Result<(), String> {
        let b = json!({ "send_to_recipient": true, "send_to_invoicer": true });
        self.call(
            "POST",
            &format!("/v2/invoicing/invoices/{id}/cancel"),
            Some(&b),
        )
        .map(|_| ())
    }

    /// Deletes an invoice that PayPal did not send yet (a draft).
    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        self.call("DELETE", &format!("/v2/invoicing/invoices/{id}"), None)
            .map(|_| ())
    }
}

/// Reads the invoice answer of PayPal.
pub fn parse_remote(v: &Value) -> Remote {
    let date = |s: &Value| {
        s.as_str()
            .and_then(|d| NaiveDate::parse_from_str(d.get(..10).unwrap_or(d), "%Y-%m-%d").ok())
    };
    let mut payments = Vec::new();
    for t in v["payments"]["transactions"]
        .as_array()
        .into_iter()
        .flatten()
    {
        payments.push(Payment {
            date: date(&t["payment_date"]),
            amount: value_of(&t["amount"]),
            method: PayMethod::from_api(t["method"].as_str().unwrap_or("")),
            note: t["note"].as_str().unwrap_or("").to_string(),
            by: "PayPal".into(),
            paypal_id: t["payment_id"].as_str().unwrap_or("").to_string(),
        });
    }
    for t in v["refunds"]["transactions"]
        .as_array()
        .into_iter()
        .flatten()
    {
        payments.push(Payment {
            date: date(&t["refund_date"]),
            amount: -value_of(&t["amount"]),
            method: PayMethod::from_api(t["method"].as_str().unwrap_or("")),
            note: "Refund".into(),
            by: "PayPal".into(),
            paypal_id: t["refund_id"].as_str().unwrap_or("").to_string(),
        });
    }
    Remote {
        status: v["status"].as_str().unwrap_or("").to_string(),
        payer_url: v["detail"]["metadata"]["recipient_view_url"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        invoicer_url: v["detail"]["metadata"]["invoicer_view_url"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        total: value_of(&v["amount"]),
        payments,
    }
}

/// Puts what PayPal says into the invoice. True if something changed.
pub fn merge(inv: &mut Invoice, r: &Remote) -> bool {
    let before = inv.clone();
    if let Some(link) = &mut inv.paypal {
        if !r.status.is_empty() {
            link.status = r.status.clone();
        }
        if !r.payer_url.is_empty() {
            link.payer_url = r.payer_url.clone();
        }
        if !r.invoicer_url.is_empty() {
            link.invoicer_url = r.invoicer_url.clone();
        }
    }
    for p in &r.payments {
        let known =
            !p.paypal_id.is_empty() && inv.payments.iter().any(|q| q.paypal_id == p.paypal_id);
        if !known {
            inv.payments.push(p.clone());
        }
    }
    if r.status == "CANCELLED" && inv.cancelled_at.is_none() {
        inv.cancelled_at = Some(Utc::now());
    }
    if matches!(
        r.status.as_str(),
        "SENT" | "UNPAID" | "PARTIALLY_PAID" | "PAID"
    ) && inv.sent_at.is_none()
    {
        inv.sent_at = Some(Utc::now());
    }
    *inv != before
}

/// The due date of an invoice sent today.
pub fn due_date(shop: &ShopSettings, today: NaiveDate) -> Option<NaiveDate> {
    (shop.invoice_due_days > 0).then(|| today + Days::new(u64::from(shop.invoice_due_days)))
}

/// The first 200 characters (the item name limit of PayPal).
fn short(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// The PayPal invoice of an invoice: the same lines, the tax as a line of
/// its own (so the total is the same to the cent), the customer, the
/// shop, the deposit.
pub fn invoice_body(
    inv: &Invoice,
    customer: Option<&Customer>,
    email: &str,
    shop: &ShopSettings,
    today: NaiveDate,
) -> Value {
    let mut items: Vec<Value> = inv
        .lines
        .iter()
        .filter(|l| l.amount() != 0.0 || !l.description.trim().is_empty())
        .map(|l: &InvoiceLine| {
            let d = if l.description.trim().is_empty() {
                "Item".to_string()
            } else {
                l.description.trim().to_string()
            };
            let mut item = json!({
                "name": short(&d, 200),
                "quantity": number(l.quantity),
                "unit_amount": money(l.unit_price),
                "unit_of_measure": "QUANTITY",
            });
            if d.chars().count() > 200 {
                item["description"] = json!(short(&d, 1000));
            }
            item
        })
        .collect();
    if !inv.tax_exempt && inv.tax > 0.0 {
        let label = if inv.tax_label.trim().is_empty() {
            "Sales tax"
        } else {
            inv.tax_label.trim()
        };
        items.push(json!({
            "name": format!("{label} ({}%)", number(inv.tax_rate)),
            "quantity": "1",
            "unit_amount": money(inv.tax),
            "unit_of_measure": "AMOUNT",
        }));
    }
    let payment_term = match inv.due.or_else(|| due_date(shop, today)) {
        Some(d) => {
            json!({ "term_type": "DUE_ON_DATE_SPECIFIED", "due_date": d.format("%Y-%m-%d").to_string() })
        }
        None => json!({ "term_type": "DUE_ON_RECEIPT" }),
    };
    let mut detail = json!({
        "invoice_number": inv.paypal_number(),
        "reference": format!("Job {}", inv.job),
        "currency_code": "USD",
        "invoice_date": today.format("%Y-%m-%d").to_string(),
        "payment_term": payment_term,
    });
    if !inv.message.trim().is_empty() {
        detail["note"] = json!(short(inv.message.trim(), 4000));
    }
    if !inv.terms.trim().is_empty() {
        detail["terms_and_conditions"] = json!(short(inv.terms.trim(), 4000));
    }
    let mut invoicer = json!({});
    if !shop.shop_name.trim().is_empty() {
        invoicer["business_name"] = json!(shop.shop_name.trim());
    }
    if !shop.website.trim().is_empty() {
        invoicer["website"] = json!(shop.website.trim());
    }
    let mut billing = json!({});
    if let Some(c) = customer {
        let mut words = c.name.split_whitespace();
        let given = words.next().unwrap_or("").to_string();
        let surname = words.collect::<Vec<_>>().join(" ");
        let mut name = json!({ "given_name": given });
        if !surname.is_empty() {
            name["surname"] = json!(surname);
        }
        billing["name"] = name;
        if !c.company.trim().is_empty() {
            billing["business_name"] = json!(c.company.trim());
        }
        let digits: String = c.phone.chars().filter(char::is_ascii_digit).collect();
        let digits = digits
            .strip_prefix('1')
            .filter(|d| d.len() == 10)
            .unwrap_or(&digits);
        if digits.len() == 10 {
            billing["phones"] =
                json!([{ "country_code": "1", "national_number": digits, "phone_type": "MOBILE" }]);
        }
    }
    if !email.trim().is_empty() {
        billing["email_address"] = json!(email.trim());
    }
    let mut config = json!({ "allow_tip": false, "tax_inclusive": false });
    let deposit = inv.deposit();
    if shop.invoice_deposit && inv.deposit_percent > 0.0 && deposit > 0.0 && deposit < inv.total() {
        config["partial_payment"] = json!({
            "allow_partial_payment": true,
            "minimum_amount_due": money(deposit),
        });
    }
    json!({
        "detail": detail,
        "invoicer": invoicer,
        "primary_recipients": [{ "billing_info": billing }],
        "items": items,
        "configuration": config,
    })
}

/// The total of the items of a PayPal invoice body (for a check).
pub fn body_total(body: &Value) -> f64 {
    let c: i64 = body["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| {
            let q: f64 = i["quantity"]
                .as_str()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0);
            ((q * value_of(&i["unit_amount"])) * 100.0).round() as i64
        })
        .sum();
    c as f64 / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use shop_job::Quote;
    use shop_job::QuoteLine;

    #[test]
    fn base64_of_credentials() {
        assert_eq!(base64(b"a:b"), "YTpi");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"abc"), "YWJj");
        assert_eq!(base64(b"abcd"), "YWJjZA==");
    }

    #[test]
    fn the_body_has_the_quote_total() {
        let shop = ShopSettings {
            shop_name: "Lucky Star Printing".into(),
            ..Default::default()
        };
        let mut q = Quote::new(1042, &shop);
        q.version = 1;
        q.rush = true;
        q.lines.push(QuoteLine {
            description: "Team shirts".into(),
            quantity: 24.0,
            unit_price: 12.0,
            materials: 40.0,
            labor_hours: 1.5,
            ..Default::default()
        });
        q.lines.push(QuoteLine {
            description: "Design".into(),
            quantity: 1.0,
            unit_price: 35.0,
            taxable: false,
            ..Default::default()
        });
        let mut inv = Invoice::from_quote(&q, "C1001");
        inv.number = 1;
        let c = Customer {
            name: "Ana Maria Ruiz".into(),
            company: "Westside Soccer".into(),
            phone: "(785) 555-0188".into(),
            ..Default::default()
        };
        let today = NaiveDate::from_ymd_opt(2026, 11, 19).unwrap();
        let b = invoice_body(&inv, Some(&c), "ana@example.com", &shop, today);
        assert_eq!(body_total(&b), q.totals().total);
        assert_eq!(b["detail"]["invoice_number"], "1042-1");
        assert_eq!(b["detail"]["payment_term"]["term_type"], "DUE_ON_RECEIPT");
        let bill = &b["primary_recipients"][0]["billing_info"];
        assert_eq!(bill["name"]["surname"], "Maria Ruiz");
        assert_eq!(bill["phones"][0]["national_number"], "7855550188");
        assert_eq!(bill["email_address"], "ana@example.com");
        assert_eq!(
            b["configuration"]["partial_payment"]["minimum_amount_due"]["value"],
            format!("{:.2}", inv.deposit())
        );
        // No deposit: no partial payment.
        let shop2 = ShopSettings {
            invoice_deposit: false,
            invoice_due_days: 14,
            ..shop.clone()
        };
        let b = invoice_body(&inv, None, "", &shop2, today);
        assert!(b["configuration"]["partial_payment"].is_null());
        assert_eq!(b["detail"]["payment_term"]["due_date"], "2026-12-03");
    }

    #[test]
    fn remote_payments_merge_once() {
        let v = json!({
            "id": "INV2-AAAA",
            "status": "PARTIALLY_PAID",
            "detail": { "metadata": { "recipient_view_url": "https://pay/x" } },
            "amount": { "currency_code": "USD", "value": "100.00" },
            "payments": { "transactions": [
                { "payment_id": "P1", "payment_date": "2026-11-19", "method": "PAYPAL",
                  "amount": { "currency_code": "USD", "value": "50.00" } }
            ] }
        });
        let r = parse_remote(&v);
        assert_eq!(r.total, 100.0);
        assert_eq!(r.payments[0].method, PayMethod::Paypal);
        let mut inv = Invoice {
            lines: vec![InvoiceLine {
                unit_price: 100.0,
                ..Default::default()
            }],
            paypal: Some(PayPalLink {
                id: "INV2-AAAA".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(merge(&mut inv, &r));
        assert_eq!(inv.paid(), 50.0);
        assert_eq!(inv.paypal.as_ref().unwrap().payer_url, "https://pay/x");
        assert!(!merge(&mut inv, &r), "the same answer changes nothing");
        assert_eq!(inv.payments.len(), 1);
    }

    #[test]
    fn error_answers_read_well() {
        let body = r#"{"name":"UNPROCESSABLE_ENTITY","message":"The requested action could not be performed.","details":[{"field":"/detail/invoice_number","issue":"DUPLICATE_INVOICE_NUMBER","description":"Invoice number already exists."}]}"#;
        let t = error_text(422, body);
        assert!(t.contains("Invoice number already exists"), "{t}");
        assert!(error_text(401, "").contains("Client ID"));
    }
}
