//! Tests of the Mockups page on the whole app: a mockup with art on the
//! front and the back, moved with the mouse, saved with the job, on the
//! mockup sheet and on the job sheet of its part.

use std::path::PathBuf;

use eframe::App;
use eframe::egui;
use shop_job::mockup::{Garment, Side};
use shop_job::{Customer, Job, JobServer, ServerInfo, WorkType};

use crate::app::{JobView, UjiApp};
use crate::settings::Settings;

const SCREEN_W: f32 = 1000.0;

/// Draws a frame of the app with these input events.
fn frame(app: &mut UjiApp, ctx: &egui::Context, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(SCREEN_W, 800.0),
        )),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        let mut frame = eframe::Frame::_new_kittest();
        app.ui(ui, &mut frame);
    });
    out.textures_delta.clear();
}

fn frames(app: &mut UjiApp, ctx: &egui::Context, n: usize) {
    for _ in 0..n {
        frame(app, ctx, Vec::new());
    }
}

fn temp_folder(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("uji-bridge-mockups-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn a_shirt_mockup_from_the_art_to_the_sheets() {
    let ctx = egui::Context::default();
    let root = temp_folder("server");
    let mut app = UjiApp::with_context(ctx.clone(), Settings::default());
    app.connect(JobServer::create(&root, ServerInfo::default()).unwrap());
    let c = app.create_customer(Customer::new("Ana Ruiz")).unwrap();
    let j = app.create_job(Job::new(&c.id, "Team shirts")).unwrap();
    let src = temp_folder("src");
    image::RgbaImage::from_pixel(200, 120, image::Rgba([20, 60, 230, 255]))
        .save(src.join("logo.png"))
        .unwrap();
    std::fs::write(
        src.join("names.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="100"><rect width="300" height="100" fill="#e2343a"/></svg>"##,
    )
    .unwrap();
    std::fs::write(src.join("order.eml"), b"Subject: 24 shirts").unwrap();
    crate::job_files::add(
        &mut app,
        vec![
            src.join("logo.png"),
            src.join("names.svg"),
            src.join("order.eml"),
        ],
    );
    crate::parts::tests_add(&mut app, WorkType::Dtf);
    crate::parts::tests_add(&mut app, WorkType::Embroidery);

    // The page without mockups, then a black tee with art on both sides.
    app.job_view = JobView::Mockups;
    frames(&mut app, &ctx, 2);
    crate::mockups::tests_add(&mut app, Garment::TShirt, "logo.png", Side::Front, 1);
    crate::mockups::tests_add(&mut app, Garment::TShirt, "names.svg", Side::Back, 1);
    frames(&mut app, &ctx, 3);
    let view = app.mockups.as_ref().unwrap();
    assert_eq!(view.shown.len(), 2, "both pieces of art are drawn");
    // Nothing is drawn past the right edge of the window.
    assert!(
        ctx.globally_used_rect().right() <= SCREEN_W + 0.5,
        "{:?}",
        ctx.globally_used_rect()
    );
    let (index, r) = view.shown[0];
    assert_eq!(index, 0);
    assert!(r.width() > 50.0, "{r:?}");

    // Drag the logo to the right and down with the mouse.
    let before = app.job.as_ref().unwrap().job.mockups[0].placements[0].clone();
    let a = r.center();
    let b = a + egui::vec2(60.0, 30.0);
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(a)]);
    frame(&mut app, &ctx, vec![button(a, true)]);
    for k in 1..=6 {
        let p = a + (b - a) * (k as f32 / 6.0);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(p)]);
    }
    frame(&mut app, &ctx, vec![button(b, false)]);
    frames(&mut app, &ctx, 1);
    let after = app.job.as_ref().unwrap().job.mockups[0].placements[0].clone();
    assert!(after.x > before.x + 100, "{before:?} -> {after:?}");
    assert!(after.top > before.top + 50, "{before:?} -> {after:?}");
    assert_eq!(after.width, before.width, "a move keeps the size");
    assert_eq!(app.mockups.as_ref().unwrap().placed, Some(0));
    assert!(app.job.as_ref().unwrap().dirty);

    // Save: the mockup is in the job record.
    assert!(app.save_job());
    let server = app.server.clone().unwrap();
    let saved = server.load_job(j.number).unwrap();
    assert_eq!(saved.mockups.len(), 1);
    assert_eq!(saved.mockups[0].placements[0], after);

    // The mockup sheet opens in the sheet window and draws.
    let sheet = crate::mockups::make_sheet(&mut app).unwrap();
    assert!(sheet.is_file());
    assert!(sheet.ends_with(PathBuf::from("mockups").join(format!("J{}-mockups.pdf", j.number))));
    assert_eq!(app.sheet.as_ref().map(|v| v.path.clone()), Some(sheet));
    frames(&mut app, &ctx, 3);

    // The job sheet of part 1 shows the mockup; part 2 has none.
    let letter =
        crate::parts::make_sheets(&mut app, crate::sheet_pdf::SheetSize::Letter, None).unwrap();
    let pages =
        crate::sheet_view::render_pages(std::fs::read(&letter).unwrap(), 30.0, false).unwrap();
    assert_eq!(pages.len(), 2);
    frames(&mut app, &ctx, 2);
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&src);
}

/// Makes a job server with a job that has mockups, to look at in the app:
/// `UJI_DEMO_DIR=<folder> cargo test demo_mockups -- --ignored`, then
/// `Uji-Bridge --server <folder> --job 1001 --mockups`.
#[test]
#[ignore]
fn demo_mockups() {
    let root = PathBuf::from(std::env::var("UJI_DEMO_DIR").expect("UJI_DEMO_DIR"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let ctx = egui::Context::default();
    let mut app = UjiApp::with_context(ctx.clone(), Settings::default());
    app.connect(JobServer::create(&root, ServerInfo::default()).unwrap());
    let mut c = Customer::new("Coach Dana Ortiz");
    c.company = "Salina Hornets Softball".into();
    let c = app.create_customer(c).unwrap();
    let mut job = Job::new(&c.id, "Hornets team shirts and caps");
    job.notes = "24 shirts (S–XL) and 24 caps. Gold on black.".into();
    app.create_job(job).unwrap();
    let src = temp_folder("demo-src");
    std::fs::write(
        src.join("hornets-logo.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="400" viewBox="0 0 400 400">
<circle cx="200" cy="200" r="190" fill="#f5b428"/><circle cx="200" cy="200" r="160" fill="#1e1e22"/>
<polygon points="200,70 232,165 332,165 251,224 282,320 200,262 118,320 149,224 68,165 168,165" fill="#f5b428"/>
</svg>"##,
    )
    .unwrap();
    std::fs::write(
        src.join("hornets-back.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="520" viewBox="0 0 1200 520">
<text x="600" y="200" font-family="Arial Black, Arial" font-weight="900" font-size="210" text-anchor="middle" fill="#f5b428">HORNETS</text>
<text x="600" y="330" font-family="Arial" font-weight="700" font-size="90" text-anchor="middle" fill="#ffffff">SALINA SOFTBALL</text>
<text x="600" y="480" font-family="Arial Black, Arial" font-weight="900" font-size="150" text-anchor="middle" fill="#f5b428">26</text>
</svg>"##,
    )
    .unwrap();
    crate::job_files::add(
        &mut app,
        vec![src.join("hornets-logo.svg"), src.join("hornets-back.svg")],
    );
    crate::parts::tests_add(&mut app, WorkType::Dtf);
    crate::parts::tests_add(&mut app, WorkType::Embroidery);
    {
        let d = app.job.as_mut().unwrap();
        d.job.parts[0].description = "Left chest and full back, 24 shirts".into();
        d.job.parts[0].art = vec!["hornets-logo.svg".into(), "hornets-back.svg".into()];
        d.job.parts[1].description = "Front logo on 24 caps".into();
        d.job.parts[1].art = vec!["hornets-logo.svg".into()];
    }
    crate::mockups::tests_add(
        &mut app,
        Garment::TShirt,
        "hornets-logo.svg",
        Side::Front,
        1,
    );
    crate::mockups::tests_add(&mut app, Garment::TShirt, "hornets-back.svg", Side::Back, 1);
    crate::mockups::tests_add(&mut app, Garment::Cap, "hornets-logo.svg", Side::Front, 2);
    {
        let d = app.job.as_mut().unwrap();
        let tee = &mut d.job.mockups[0];
        tee.name = "Black tee".into();
        tee.color = [30, 30, 34];
        // Left chest.
        tee.placements[0].x = 400;
        tee.placements[0].top = 250;
        tee.placements[0].width = 350;
        let cap = &mut d.job.mockups[1];
        cap.name = "Black cap".into();
        cap.color = [30, 30, 34];
        cap.placements[0].width = 250;
        cap.placements[0].top = -310;
    }
    assert!(app.save_job());
    crate::mockups::make_sheet(&mut app).unwrap();
    crate::parts::make_sheets(&mut app, crate::sheet_pdf::SheetSize::Letter, None).unwrap();
    let _ = std::fs::remove_dir_all(&src);
}
