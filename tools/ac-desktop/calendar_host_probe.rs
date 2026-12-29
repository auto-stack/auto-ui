// Staged by calendar_service.py --probe next to the generated service and AC root.
#![allow(unused, non_snake_case)]
include!("calendar_service.rs");

mod ac_root;
use serde_json::{json, Value};
fn check_state(root: &ac_root::Root, stage: &str) -> Result<Value, String> {
    let s = root.state()?;
    let subset = [
        "st_year",
        "st_month",
        "st_today",
        "st_selected_date",
        "st_selected_ymd",
        "st_view_mode",
        "st_day_events",
        "st_store_rev",
        "st_store_err",
        "st_form_open",
        "st_f_title",
        "st_clock_ok",
    ]
    .map(|k| (k.to_string(), s[k].clone()))
    .into_iter()
    .collect();
    eprintln!("{stage} {}", Value::Object(subset));
    std::fs::write(
        format!("state-{stage}.json"),
        serde_json::to_vec_pretty(&s).unwrap(),
    )
    .unwrap();
    assert_eq!(s["st_store_err"], "");
    Ok(s)
}
fn main() -> Result<(), String> {
    let local = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join(format!(
            "trial-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    std::fs::create_dir(&local).unwrap();
    std::env::set_current_dir(&local).unwrap();
    for k in [
        "WORK_ITEMS_FP_CRED",
        "WORK_ITEMS_FP_URL",
        "WORK_ITEMS_DAEMON",
        "013_TODO_DAEMON",
    ] {
        std::env::remove_var(k);
    }
    std::env::set_var("AUTO_CALENDAR_DATA", local.join("data"));
    std::env::set_var("AUTO_CALENDAR_TEST_MODE", "1");
    std::env::set_var("AUTO_CALENDAR_FAKE_DATE", "2028-02-29");
    std::env::set_var("AUTO_CALENDAR_FAKE_TIME", "08:30");
    eprintln!("isolated {:?}", local);
    let mut root = ac_root::Root::new()?;
    let s = check_state(&root, "init")?;
    assert_eq!(s["st_today_ymd"], 20280229);
    assert_eq!(s["st_selected_date"], "2028-02-29");
    assert_eq!(s["st_day_events"], json!([]));
    let jump = [json!("2029-03-02"), json!(20290302)];
    root.on("JumpToDate", &jump)?;
    let s = check_state(&root, "jump")?;
    assert_eq!(s["st_selected_date"], "2029-03-02");
    assert_eq!(
        (s["st_year"].as_i64(), s["st_month"].as_i64()),
        (Some(2029), Some(3))
    );
    root.on("OpenCreate", &[])?;
    let title = json!("原生日历 AC 测试🌙");
    root.on("FormTitle", &[title.clone()])?;
    let s = check_state(&root, "form")?;
    assert_eq!(s["st_f_title"], title);
    root.on("SaveForm", &[])?;
    let s = check_state(&root, "saved")?;
    assert_eq!(s["st_form_open"], false);
    assert_eq!(s["st_day_events"][0]["title"], title);
    assert_eq!(s["st_store_rev"], 1);
    let before = root.state()?;
    let mut again = ac_root::Root::new()?;
    assert_eq!(check_state(&again, "otherday")?["st_day_events"], json!([]));
    again.on("JumpToDate", &jump)?;
    let s = check_state(&again, "reopened")?;
    assert_eq!(s["st_day_events"][0]["title"], title);
    assert_eq!(s["st_day_events"][0]["start"], "2029-03-02 09:00");
    assert_eq!(root.state()?, before);
    let ev = &s["st_day_events"][0];
    again.on(
        "OpenEdit",
        &[
            ev["id"].clone(),
            s["st_store_rev"].clone(),
            ev["title"].clone(),
            ev["start"].clone(),
            ev["end"].clone(),
            ev["notes"].clone(),
        ],
    )?;
    let updated = json!("日历 &category=测试 ‘updated’");
    let notes = json!("Line 1\nLine 2 \"quoted\" & \\");
    again.on("FormTitle", &[updated.clone()])?;
    again.on("FormNotes", &[notes.clone()])?;
    again.on("SaveForm", &[])?;
    let edited = check_state(&again, "edited")?;
    assert_eq!(edited["st_form_open"], false);
    assert_eq!(edited["st_day_events"][0]["title"], updated);
    assert_eq!(edited["st_day_events"][0]["notes"], notes);
    assert_eq!(edited["st_store_rev"], 2);
    assert_eq!(root.state()?, before);
    again.on("SetSearchQuery", &[updated.clone()])?;
    again.on("RunSearch", &[])?;
    let searched = check_state(&again, "search")?;
    assert_eq!(searched["st_search_results"][0]["title"], updated);
    again.on("ClearSearch", &[])?;
    for mode in ["month", "week", "agenda", "year", "day"] {
        again.on("SetView", &[json!(mode)])?;
        assert_eq!(again.state()?["st_view_mode"], mode);
    }
    again.on(
        "DeleteEvent",
        &[ev["id"].clone(), edited["st_store_rev"].clone()],
    )?;
    let deleted = check_state(&again, "deleted")?;
    assert_eq!(deleted["st_day_events"], json!([]));
    assert_eq!(deleted["st_store_rev"], 3);
    assert_eq!(root.state()?, before);
    eprintln!("CRUD and search verified. Closing roots.");
    drop(again);
    drop(root);
    let mut after = ac_root::Root::new()?;
    after.on("JumpToDate", &jump)?;
    let empty = check_state(&after, "empty")?;
    assert_eq!(empty["st_day_events"], json!([]));
    assert_eq!(empty["st_store_rev"], 3);
    drop(after);
    eprintln!(
        "PASS AC isolated init, jump, event CRUD, search, views, dual roots, close, persisted read"
    );
    Ok(())
}
