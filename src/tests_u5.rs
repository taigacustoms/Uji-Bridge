//! Tests of U5 (invoices and payment): an invoice from an accepted quote,
//! payments in the shop, and the whole PayPal path against a small fake
//! PayPal server on this computer (no real money, no internet).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use eframe::App;
use eframe::egui;
use serde_json::{Value, json};
use shop_job::catalog::Show;
use shop_job::{
    Customer, Invoice, InvoiceState, Job, JobServer, Quote, QuoteLine, QuoteStatus, ServerInfo,
};

use crate::app::{JobView, UjiApp};
use crate::paypal::{self, Client};
use crate::settings::Settings;

fn frames(app: &mut UjiApp, ctx: &egui::Context, n: usize) {
    for _ in 0..n {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let mut frame = eframe::Frame::_new_kittest();
            app.ui(ui, &mut frame);
        });
        out.textures_delta.clear();
    }
}

fn temp_folder(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("uji-bridge-u5-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn lines() -> Vec<QuoteLine> {
    vec![
        QuoteLine {
            description: "Team shirts, front print".into(),
            quantity: 24.0,
            unit_price: 12.0,
            materials: 40.0,
            labor_hours: 1.5,
            ..Default::default()
        },
        QuoteLine {
            description: "Logo clean-up".into(),
            quantity: 1.0,
            unit_price: 35.0,
            taxable: false,
            ..Default::default()
        },
    ]
}

#[test]
fn an_accepted_quote_becomes_an_invoice_and_gets_paid_in_the_shop() {
    let ctx = egui::Context::default();
    let root = temp_folder("shop");
    let mut app = UjiApp::with_context(ctx.clone(), Settings::default());
    app.connect(JobServer::create(&root, ServerInfo::default()).unwrap());
    let c = app.create_customer(Customer::new("Dan Price")).unwrap();
    let j = app.create_job(Job::new(&c.id, "Team shirts")).unwrap();
    app.open_job(j.number);
    app.job_view = JobView::Quotes;
    frames(&mut app, &ctx, 2);
    crate::quotes::tests_new_quote(&mut app, j.number);
    {
        let v = app.quotes.as_mut().unwrap();
        v.list[v.sel].lines = lines();
        v.list[v.sel].rush = true;
        v.dirty = true;
    }
    crate::quotes::tests_accept(&mut app);
    let q = app.quotes.as_ref().unwrap().current().unwrap().clone();
    assert_eq!(q.status, QuoteStatus::Accepted);
    frames(&mut app, &ctx, 2);

    // Make Invoice: the same total as the quote; the Invoices page opens.
    crate::invoices::from_quote(&mut app, j.number, q.version);
    assert_eq!(app.job_view, JobView::Invoices);
    let inv = app.catalog.invoices[&(j.number, 1)].clone();
    assert_eq!(inv.total(), q.totals().total);
    assert_eq!(inv.state(), InvoiceState::Draft);
    frames(&mut app, &ctx, 3);

    // The windows draw.
    crate::invoices::tests_open_send(&mut app, j.number);
    frames(&mut app, &ctx, 2);
    app.invoice_dialog = None;
    crate::invoices::tests_open_pay_and_send(&mut app, j.number);
    frames(&mut app, &ctx, 2);
    app.invoice_dialog = None;

    // The deposit in cash, then the rest: partly paid, then paid.
    let deposit = inv.deposit();
    crate::invoices::tests_record_payment(&mut app, j.number, 1, deposit);
    let server = app.server.clone().unwrap();
    let inv = server.load_invoice(j.number, 1).unwrap();
    assert_eq!(inv.state(), InvoiceState::PartlyPaid);
    assert_eq!(inv.payments[0].by, server.computer());
    let mut cat = shop_job::Catalog::default();
    cat.refresh(&server);
    let f = shop_job::catalog::JobFilter {
        show: Show::Unpaid,
        ..Default::default()
    };
    assert_eq!(cat.find_jobs(&f, UjiApp::today()).len(), 1);
    crate::invoices::tests_record_payment(&mut app, j.number, 1, inv.balance());
    let inv = server.load_invoice(j.number, 1).unwrap();
    assert_eq!(inv.state(), InvoiceState::Paid);
    cat.refresh(&server);
    assert!(cat.find_jobs(&f, UjiApp::today()).is_empty());
    assert_eq!(cat.job_money(j.number), Some((inv.total(), 0.0)));
    frames(&mut app, &ctx, 3);

    // An empty invoice, cancelled (it stays in the list as Cancelled).
    let blank = server
        .new_invoice(Invoice {
            job: j.number,
            customer: c.id.clone(),
            ..Default::default()
        })
        .unwrap();
    crate::invoices::tests_cancel(&mut app, j.number, blank.number);
    assert_eq!(
        server.load_invoice(j.number, blank.number).unwrap().state(),
        InvoiceState::Cancelled
    );
    frames(&mut app, &ctx, 2);
}

// ---------- a fake PayPal ----------

#[derive(Default)]
struct Fake {
    created: Option<Value>,
    sent: bool,
    paid: bool,
    recorded: Vec<Value>,
    calls: Vec<String>,
}

/// A fake PayPal API on 127.0.0.1. Returns its address.
fn fake_paypal(state: Arc<Mutex<Fake>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            if reader.read_line(&mut first).is_err() {
                continue;
            }
            let mut len = 0usize;
            let mut auth = String::new();
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                let lower = h.to_ascii_lowercase();
                if let Some(v) = lower.strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                }
                if lower.starts_with("authorization:") {
                    auth = h.to_string();
                }
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let mut parts = first.split_whitespace();
            let method = parts.next().unwrap_or("").to_string();
            let path = parts.next().unwrap_or("").to_string();
            let mut s = state.lock().unwrap();
            s.calls.push(format!("{method} {path}"));
            let (status, answer) = match (method.as_str(), path.as_str()) {
                ("POST", "/v1/oauth2/token") => {
                    if auth.contains(&format!("Basic {}", "aWQ6c2VjcmV0")) {
                        (200, json!({ "access_token": "T", "expires_in": 3600 }))
                    } else {
                        (401, json!({ "error": "invalid_client" }))
                    }
                }
                ("POST", "/v2/invoicing/invoices") => {
                    s.created = Some(body);
                    (201, json!({ "id": "INV2-TEST", "status": "DRAFT" }))
                }
                ("POST", "/v2/invoicing/invoices/INV2-TEST/send") => {
                    s.sent = true;
                    (200, json!({ "href": "https://pay.example/INV2-TEST" }))
                }
                ("POST", "/v2/invoicing/invoices/INV2-TEST/payments") => {
                    s.recorded.push(body);
                    (
                        200,
                        json!({ "payment_id": format!("REC{}", s.recorded.len()) }),
                    )
                }
                ("GET", "/v2/invoicing/invoices/INV2-TEST") => {
                    let total = s
                        .created
                        .as_ref()
                        .map(paypal::body_total)
                        .unwrap_or_default();
                    let mut tx: Vec<Value> = s
                        .recorded
                        .iter()
                        .enumerate()
                        .map(|(i, r)| {
                            json!({ "payment_id": format!("REC{}", i + 1), "method": r["method"],
                                    "payment_date": r["payment_date"], "amount": r["amount"] })
                        })
                        .collect();
                    let recorded: f64 = s
                        .recorded
                        .iter()
                        .map(|r| {
                            r["amount"]["value"]
                                .as_str()
                                .unwrap()
                                .parse::<f64>()
                                .unwrap()
                        })
                        .sum();
                    if s.paid {
                        tx.push(json!({ "payment_id": "PP1", "method": "PAYPAL", "payment_date": "2026-11-20",
                                         "amount": { "currency_code": "USD", "value": format!("{:.2}", total - recorded) } }));
                    }
                    let status = if s.paid {
                        "PAID"
                    } else if s.sent {
                        "SENT"
                    } else {
                        "DRAFT"
                    };
                    (
                        200,
                        json!({
                            "id": "INV2-TEST",
                            "status": status,
                            "detail": { "metadata": {
                                "recipient_view_url": "https://pay.example/INV2-TEST",
                                "invoicer_view_url": "https://shop.example/INV2-TEST" } },
                            "amount": { "currency_code": "USD", "value": format!("{total:.2}") },
                            "payments": { "transactions": tx }
                        }),
                    )
                }
                _ => (404, json!({ "message": "not found" })),
            };
            drop(s);
            let text = answer.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
            let _ = stream.flush();
        }
    });
    addr
}

#[test]
fn paypal_sends_the_same_total_and_the_payment_comes_back() {
    let root = temp_folder("paypal");
    let server = JobServer::create(&root, ServerInfo::default())
        .unwrap()
        .with_name("PC1");
    let c = server.new_customer(Customer::new("Ana Ruiz")).unwrap();
    let job = server.new_job(Job::new(&c.id, "Shirts")).unwrap();
    let settings = server.load_settings().unwrap();
    let mut q = Quote::new(job.number, &settings);
    q.lines = lines();
    q.rush = true;
    q.status = QuoteStatus::Accepted;
    let q = server.new_quote(q).unwrap();
    let inv = server.new_invoice(Invoice::from_quote(&q, &c.id)).unwrap();

    let fake = Arc::new(Mutex::new(Fake::default()));
    let base = fake_paypal(fake.clone());

    // A wrong secret: a clear message.
    let mut bad = Client::new(&base, "id", "nope");
    assert!(bad.test().unwrap_err().contains("Client ID"));

    let mut client = Client::new(&base, "id", "secret");
    client.test().unwrap();
    let text = crate::invoices::tests_send(&server, &mut client, job.number, inv.number).unwrap();
    assert!(text.contains("sent with PayPal"), "{text}");
    {
        let f = fake.lock().unwrap();
        let body = f.created.as_ref().unwrap();
        assert_eq!(paypal::body_total(body), q.totals().total);
        assert!(f.sent);
    }
    let sent = server.load_invoice(job.number, inv.number).unwrap();
    let link = sent.paypal.clone().unwrap();
    assert_eq!(link.id, "INV2-TEST");
    assert_eq!(link.payer_url, "https://pay.example/INV2-TEST");
    assert_eq!(sent.state(), InvoiceState::Sent);
    assert_eq!(sent.sent_to, "ana@example.com");

    // A second try does not make a second PayPal invoice.
    crate::invoices::tests_send(&server, &mut client, job.number, inv.number).unwrap();
    let creates = fake
        .lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| *c == "POST /v2/invoicing/invoices")
        .count();
    assert_eq!(creates, 1);

    // A cash deposit in the shop is recorded at PayPal too.
    let id = client
        .record_payment(
            "INV2-TEST",
            &shop_job::Payment {
                amount: 100.0,
                method: shop_job::invoice::PayMethod::Cash,
                ..Default::default()
            },
        )
        .unwrap();
    server
        .add_payment(
            job.number,
            inv.number,
            shop_job::Payment {
                amount: 100.0,
                paypal_id: id,
                ..Default::default()
            },
        )
        .unwrap();

    // The customer pays the rest online; the check finds it.
    fake.lock().unwrap().paid = true;
    let mut now = server.load_invoice(job.number, inv.number).unwrap();
    let r = client.fetch("INV2-TEST").unwrap();
    assert!(paypal::merge(&mut now, &r));
    let now = server.save_invoice(&now).unwrap();
    assert_eq!(now.state(), InvoiceState::Paid);
    assert_eq!(now.payments.len(), 2, "the cash payment is not there twice");
    assert_eq!(now.balance(), 0.0);
}

/// Makes a job server with an invoice to look at:
/// `UJI_DEMO_DIR=<folder> cargo test demo_invoice_server -- --ignored`.
#[test]
#[ignore]
fn demo_invoice_server() {
    let root = PathBuf::from(std::env::var("UJI_DEMO_DIR").expect("UJI_DEMO_DIR"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let server = JobServer::create(
        &root,
        ServerInfo {
            shop_name: "Lucky Star Printing".into(),
            ..Default::default()
        },
    )
    .unwrap()
    .with_name("DESK-1");
    let c = server
        .new_customer(Customer {
            name: "Dan Price".into(),
            company: "Westside Youth Soccer".into(),
            email: "coach@example.com".into(),
            ..Default::default()
        })
        .unwrap();
    let job = server.new_job(Job::new(&c.id, "Team jerseys")).unwrap();
    let mut q = Quote::new(job.number, &server.load_settings().unwrap());
    q.lines = lines();
    q.status = QuoteStatus::Accepted;
    let q = server.new_quote(q).unwrap();
    let mut inv = Invoice::from_quote(&q, &c.id);
    inv.sent_at = Some(chrono::Utc::now());
    inv.sent_to = "coach@example.com".into();
    inv.paypal = Some(shop_job::invoice::PayPalLink {
        id: "INV2-DEMO".into(),
        sandbox: true,
        status: "PARTIALLY_PAID".into(),
        payer_url: "https://www.sandbox.paypal.com/invoice/p/#DEMO".into(),
        invoicer_url: String::new(),
    });
    inv.payments.push(shop_job::Payment {
        date: Some(UjiApp::today()),
        amount: inv.deposit(),
        method: shop_job::invoice::PayMethod::Paypal,
        by: "PayPal".into(),
        paypal_id: "PP1".into(),
        ..Default::default()
    });
    server.new_invoice(inv).unwrap();
    let job2 = server.new_job(Job::new(&c.id, "Window decals")).unwrap();
    let mut q2 = Quote::new(job2.number, &server.load_settings().unwrap());
    q2.lines = vec![QuoteLine {
        description: "Store hours decal".into(),
        quantity: 2.0,
        unit_price: 30.0,
        ..Default::default()
    }];
    let q2 = server.new_quote(q2).unwrap();
    server.new_invoice(Invoice::from_quote(&q2, &c.id)).unwrap();
}
