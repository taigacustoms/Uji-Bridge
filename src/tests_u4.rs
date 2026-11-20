//! Tests of U4 (parts and sheets), the files of a job (preview, rename,
//! move to another job) and the repeat items, on the whole app.

use std::path::PathBuf;

use eframe::App;
use eframe::egui;
use shop_job::{Customer, Job, JobServer, PartState, ServerInfo, WorkType};

use crate::app::{JobView, UjiApp};
use crate::settings::Settings;

/// Draws some frames of the app.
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
    let p = std::env::temp_dir().join(format!("uji-bridge-u4-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn app_with_server(name: &str) -> (UjiApp, egui::Context, PathBuf) {
    let ctx = egui::Context::default();
    let root = temp_folder(name);
    let mut app = UjiApp::with_context(ctx.clone(), Settings::default());
    app.connect(JobServer::create(&root, ServerInfo::default()).unwrap());
    (app, ctx, root)
}

#[test]
fn parts_sheets_and_the_floor_status() {
    let (mut app, ctx, root) = app_with_server("parts");
    let c = app.create_customer(Customer::new("Ana Ruiz")).unwrap();
    let j = app.create_job(Job::new(&c.id, "Truck doors")).unwrap();
    let src = temp_folder("parts-src");
    std::fs::write(
        src.join("door.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="40"><rect width="100" height="40" fill="#123456"/></svg>"##,
    )
    .unwrap();
    crate::job_files::add(&mut app, vec![src.join("door.svg")]);

    // Two parts on the Parts page; the art of the first.
    app.job_view = JobView::Parts;
    frames(&mut app, &ctx, 2);
    crate::parts::tests_add(&mut app, WorkType::Vinyl);
    crate::parts::tests_add(&mut app, WorkType::Embroidery);
    {
        let d = app.job.as_mut().unwrap();
        d.job.parts[0].art.push("door.svg".into());
        d.job.parts[0].machine = "Vevor 56\"".into();
        d.job.parts[1].machine = "Tajima TMEX-C1201".into();
    }
    frames(&mut app, &ctx, 3);

    // Send part 1: the job is saved, the part folder has its ticket.
    crate::parts::send(&mut app, 1);
    let server = app.server.clone().unwrap();
    let saved = server.load_job(j.number).unwrap();
    assert_eq!(saved.parts.len(), 2);
    let p1 = saved.parts[0].clone();
    assert_eq!(server.part_ticket(j.number, &p1).unwrap().art, ["door.svg"]);
    assert!(app.parts.as_ref().unwrap().sent.contains_key(&1));

    // Done (as the floor program would set it).
    crate::parts::tests_set_status(&mut app, 1, PartState::Done);
    assert_eq!(
        app.parts.as_ref().unwrap().status[&1].state,
        PartState::Done
    );
    frames(&mut app, &ctx, 2);

    // The sheets: all parts on Letter, one machine on 4x6.
    let all =
        crate::parts::make_sheets(&mut app, crate::sheet_pdf::SheetSize::Letter, None).unwrap();
    let text = String::from_utf8_lossy(&std::fs::read(&all).unwrap()).to_string();
    assert!(text.contains("/Count 2") && text.contains("/Subtype /Image"));
    // The sheets open in the sheet window of Uji-Bridge (no PDF program),
    // and the window draws.
    {
        let v = app.sheet.as_ref().expect("the sheet window is open");
        assert_eq!(v.path, all);
        assert_eq!(v.paper, crate::sheet_view::Paper::Letter);
    }
    frames(&mut app, &ctx, 3);
    assert!(app.sheet.is_some());
    let one = crate::parts::make_sheets(
        &mut app,
        crate::sheet_pdf::SheetSize::Label4x6,
        Some("Vevor 56\""),
    )
    .unwrap();
    assert!(
        one.ends_with(format!("J{}-4x6-vevor-56.pdf", j.number)),
        "{one:?}"
    );
    let text = String::from_utf8_lossy(&std::fs::read(&one).unwrap()).to_string();
    assert!(text.contains("/Count 1"));
    assert_eq!(
        app.sheet.as_ref().map(|v| v.paper),
        Some(crate::sheet_view::Paper::Label)
    );
    frames(&mut app, &ctx, 3);
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&src);
}

#[test]
fn files_preview_rename_and_move_to_another_job() {
    let (mut app, ctx, root) = app_with_server("move");
    let c = app.create_customer(Customer::new("Ana")).unwrap();
    let a = app.create_job(Job::new(&c.id, "A")).unwrap().number;
    let b = app.create_job(Job::new(&c.id, "B")).unwrap().number;
    app.open_job(a);
    app.job_view = JobView::Files;
    let src = temp_folder("move-src");
    let png = src.join("logo.png");
    image::RgbaImage::from_pixel(64, 32, image::Rgba([10, 200, 40, 255]))
        .save(&png)
        .unwrap();
    std::fs::write(src.join("order.eml"), b"Subject: 20 decals").unwrap();
    crate::job_files::add(&mut app, vec![png, src.join("order.eml")]);
    let server = app.server.clone().unwrap();
    let logo = server.files_folder(a).join("logo.png");

    // Select the picture: its preview loads in the background.
    app.job_files.as_mut().unwrap().selected = Some(logo.clone());
    let shown = |ctx: &egui::Context| {
        ctx.tex_manager()
            .read()
            .allocated()
            .any(|(_, m)| m.name.starts_with("preview:"))
    };
    for _ in 0..300 {
        frames(&mut app, &ctx, 1);
        if shown(&ctx) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(shown(&ctx), "the preview of the picture is shown");

    // A part uses the file; Rename keeps the part right.
    crate::parts::tests_add(&mut app, WorkType::Vinyl);
    app.job.as_mut().unwrap().job.parts[0]
        .art
        .push("logo.png".into());
    assert!(crate::job_files::rename(&mut app, a, &logo, "front.png"));
    assert_eq!(app.job.as_ref().unwrap().job.parts[0].art, ["front.png"]);
    let front = server.files_folder(a).join("front.png");
    assert_eq!(
        app.job_files.as_ref().unwrap().selected.as_ref(),
        Some(&front)
    );

    // Dragged onto job B with Ctrl (copy), then the other file is moved.
    let drag = crate::job_files::FileDrag {
        job: a,
        path: front.clone(),
        name: "front.png".into(),
    };
    crate::job_files::dropped_on_job(&mut app, &drag, b, true);
    assert!(front.is_file() && server.files_folder(b).join("front.png").is_file());
    let eml = server.files_folder(a).join("order.eml");
    assert!(crate::job_files::transfer(&mut app, a, &eml, b, false));
    assert!(!eml.exists());
    assert_eq!(server.list_files(b).len(), 2);
    assert_eq!(app.job_files.as_ref().unwrap().files.len(), 1);

    // The windows draw.
    app.file_form = Some(crate::job_files::FileForm::Transfer {
        from: a,
        path: front.clone(),
        copy: false,
        query: String::new(),
        focus: true,
    });
    frames(&mut app, &ctx, 2);
    app.file_form = Some(crate::job_files::FileForm::Rename {
        job: a,
        path: front,
        name: "x.png".into(),
        focus: true,
    });
    frames(&mut app, &ctx, 2);
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&src);
}

#[test]
fn a_repeat_item_makes_the_next_order_in_one_step() {
    let (mut app, ctx, root) = app_with_server("repeat");
    let c = app.create_customer(Customer::new("Ruiz Roofing")).unwrap();
    let j = app.create_job(Job::new(&c.id, "Hard hat decals")).unwrap();
    crate::parts::tests_add(&mut app, WorkType::Vinyl);
    app.job.as_mut().unwrap().job.parts[0].quantity = 20;
    app.job.as_mut().unwrap().job.notes = "2 in round".into();
    assert!(app.save_job());
    crate::quotes::tests_new_quote(&mut app, j.number);
    let v = app.quotes.as_mut().unwrap();
    v.list[0].lines.push(shop_job::QuoteLine {
        description: "Hard hat decal".into(),
        quantity: 20.0,
        unit_price: 1.5,
        ..Default::default()
    });
    v.dirty = true;
    assert!(crate::quotes::save(&mut app));

    // Save as Repeat Item: the window takes the quote lines.
    crate::repeat::open_save(&mut app);
    frames(&mut app, &ctx, 2);
    assert!(crate::repeat::tests_save_form(&mut app));
    let server = app.server.clone().unwrap();
    let items = server.repeat_items(&c.id);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].lines.len(), 1);
    let item = items[0].clone();

    // The customer page shows it; Reorder opens its window.
    app.go_to_customer(&c.id);
    frames(&mut app, &ctx, 2);
    assert_eq!(app.repeat.as_ref().unwrap().items.len(), 1);
    crate::repeat::open_reorder(&mut app, item.clone());
    frames(&mut app, &ctx, 2);
    app.repeat_form = None;

    // The reorder: a new job with the part, the instructions and a quote.
    let n = crate::repeat::reorder(&mut app, &item, None, false).unwrap();
    assert_ne!(n, j.number);
    assert_eq!(app.job.as_ref().unwrap().job.number, n);
    let new = server.load_job(n).unwrap();
    assert_eq!(new.parts[0].quantity, 20);
    assert_eq!(new.notes, "2 in round");
    assert_eq!(server.load_quotes(n).unwrap()[0].lines[0].unit_price, 1.5);
    assert_eq!(server.repeat_items(&c.id)[0].jobs, [n]);
    frames(&mut app, &ctx, 2);

    // The New Job window offers the item for this customer.
    app.forms.new_job(Some(c.id.clone()));
    frames(&mut app, &ctx, 2);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn requests_from_the_floor_are_answered() {
    let (mut app, ctx, root) = app_with_server("requests");
    let c = app.create_customer(Customer::new("Ana")).unwrap();
    let j = app.create_job(Job::new(&c.id, "Decals")).unwrap();
    crate::parts::tests_add(&mut app, WorkType::Vinyl);
    assert!(app.save_job());
    let server = app.server.clone().unwrap();
    let part = server.load_job(j.number).unwrap().parts[0].clone();
    // The vinyl PC asks (as GinkgoCutFL does).
    let floor = JobServer::open(&root).unwrap().with_name("Ana @ VINYL-PC");
    floor
        .request_part(j.number, &part, "GinkgoCutFL", "Need more red vinyl")
        .unwrap();
    crate::requests::load(&mut app);
    assert_eq!(crate::requests::open_count(&app), 1);
    app.requests_view.open = true;
    app.job_view = JobView::Parts;
    frames(&mut app, &ctx, 3);
    assert_eq!(
        app.parts.as_ref().unwrap().status[&1].state,
        PartState::Request
    );
    let r = app.requests[0].clone();
    crate::requests::tests_answer(&mut app, &r, "On the shelf by the door");
    assert_eq!(crate::requests::open_count(&app), 0);
    assert_eq!(floor.requests(false)[0].answer, "On the shelf by the door");
    app.requests_view.show_done = true;
    frames(&mut app, &ctx, 2);
    let _ = std::fs::remove_dir_all(&root);
}
