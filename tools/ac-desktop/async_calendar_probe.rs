// Append in a test host using the actual Calendar App and static services.
fn main() {
    use std::time::{Duration, Instant};
    fn pump(app: &mut App) {
        let deadline = Instant::now() + Duration::from_secs(4);
        while let Some(msg) = app.tick_msg() {
            assert!(Instant::now() < deadline, "UI driver did not settle");
            assert_eq!(app.tick_interval_ms(), Some(8));
            app.on(msg);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(app.tick_interval_ms().is_none());
    }
    install_generated_ui_host();
    if std::env::args().any(|v| v == "--iced-probe") {
        auto_ui_runtime::ui::iced::run_app::<Live>().unwrap();
        panic!("event loop closed before the response");
    }
    let mut a = App::new();
    let mut b = App::new();
    assert!(a.tick_msg().is_none());
    let seen = a.__ac.0.borrow().version();
    assert!(a.dispatch_named("ExportIcs", None));
    assert!(a.__reads.busy());
    assert_eq!(a.__ac.0.borrow().version(), seen);
    assert!(a.store.ics_export_text.is_empty());
    std::hint::black_box(a.view());
    // A different live root keeps its own clock and request lifetime.
    assert!(b.tick_msg().is_none());
    b.on(AppMsg::ExportIcs);
    assert!(b.__reads.busy());
    a.__ac_dispatch("SetSearchQuery", &[serde_json::json!("异步 🗓")]);
    a.on(AppMsg::RunSearch);
    assert!(a.store.search_query.is_empty());
    pump(&mut b);
    assert!(
        b.store.ics_export_text.contains("BEGIN:VCALENDAR"),
        "{}",
        b.store.ics_status_msg
    );
    assert!(a.__reads.busy());
    pump(&mut a);
    assert_eq!(a.store.ics_export_text, b.store.ics_export_text);
    assert_eq!(a.store.search_query, "异步 🗓");
    assert!(a.store.search_active, "{}", a.store.store_err);
    assert_eq!(a.__ac.0.borrow().version(), seen + 3);
    assert!(!b.store.search_active);
    b.on(AppMsg::RunSearch); // empty query needs no service
    assert!(b.tick_interval_ms().is_none());
    a.on(AppMsg::ExportIcs);
    drop(a);
    b.on(AppMsg::ExportIcs);
    pump(&mut b);
    println!("PASS pending, view, FIFO, independent roots, empty input, drop and reuse");
}

// Let the production renderer choose its subscription. No manual pumping.
#[derive(Clone, Debug)]
struct Live(App);
impl Default for Live {
    fn default() -> Self {
        let mut app = App::new();
        app.on(AppMsg::ExportIcs);
        assert!(app.__reads.busy());
        Self(app)
    }
}
impl Component for Live {
    type Msg = AppMsg;
    fn tick_interval_ms(&self) -> Option<u32> {
        self.0.tick_interval_ms()
    }
    fn tick_msg(&self) -> Option<AppMsg> {
        self.0.tick_msg()
    }
    fn view(&self) -> View<AppMsg> {
        self.0.view()
    }
    fn on(&mut self, msg: AppMsg) {
        self.0.on(msg);
        if !self.0.__reads.busy() {
            assert!(self.0.store.ics_export_text.contains("BEGIN:VCALENDAR"));
            assert!(self.0.tick_interval_ms().is_none());
            println!("PASS iced task delivered and polling stopped");
            std::process::exit(0);
        }
    }
}
