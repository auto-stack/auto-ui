//! Linked only into an external copy of the measured desktop project.
use super::*;
use auto_ui_runtime::ui::iced::IntoIcedElement;
use std::hint::black_box;
use std::time::Instant;

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct Counters {
    cb: u32,
    faults: u32,
    peak_ws: usize,
    ws: usize,
    pool: [usize; 4],
    pagefile: usize,
    peak_pagefile: usize,
    private_bytes: usize,
}
#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn K32GetProcessMemoryInfo(process: isize, data: *mut Counters, bytes: u32) -> i32;
}
#[cfg(windows)]
fn memory() -> [usize; 4] {
    let mut c = Counters::default();
    let bytes = size_of::<Counters>() as u32;
    c.cb = bytes;
    // SAFETY: -1 is GetCurrentProcess(). Counters is a PROCESS_MEMORY_COUNTERS_EX.
    assert_ne!(unsafe { K32GetProcessMemoryInfo(-1, &mut c, bytes) }, 0);
    [c.ws, c.private_bytes, c.peak_ws, c.peak_pagefile]
}

#[cfg(target_os = "linux")]
fn memory() -> [usize; 4] {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let mut rss = 0usize;
    let mut anon = 0usize;
    let mut hwm = 0usize;
    let mut peak = 0usize;
    for line in status.lines() {
        let kb = |prefix: &str| {
            line.strip_prefix(prefix)
                .and_then(|rest| rest.split_whitespace().next())
                .and_then(|n| n.parse::<usize>().ok())
                .map(|v| v * 1024)
        };
        if let Some(v) = kb("VmRSS:") { rss = v; }
        else if let Some(v) = kb("RssAnon:") { anon = v; }
        else if let Some(v) = kb("VmHWM:") { hwm = v; }
        else if let Some(v) = kb("VmPeak:") { peak = v; }
    }
    [rss, anon, hwm, peak]
}

fn eval(case: &str) -> String {
    let (expr, prec) = match case {
        "add" => ("2+3", 34),
        "decimal" => ("0.1+0.2", 34),
        "precedence" => ("2+3*4", 34),
        "fraction" => ("1/3", 50),
        "root" => ("sqrt(81)", 34),
        "word" => {
            let v = app::p64_eval_expr(
                black_box("0xFFFFFFFF*0xFFFFFFFF").into(),
                "DEC".into(),
                64,
                false,
            );
            assert!(app::p64_eval_is_ok(v.clone()));
            return app::p64_eval_val(v);
        }
        _ => panic!("unknown arithmetic case"),
    };
    app::eval_expr_prec(
        black_box(expr).into(),
        "DEG".into(),
        "0".into(),
        "NORM".into(),
        prec,
    )
}

fn answer(case: &str) -> String {
    match case {
        "add" => "OK:5".into(),
        "decimal" => "OK:0.3".into(),
        "precedence" => "OK:14".into(),
        "fraction" => format!("OK:0.{}", "3".repeat(50)),
        "root" => "OK:9".into(),
        "word" => "65535:65534:0:1".into(),
        _ => unreachable!(),
    }
}

fn arithmetic(case: &str, n: usize) -> Value {
    let expected = answer(case);
    let start = Instant::now();
    let first = eval(case);
    let cold = start.elapsed().as_nanos() as u64;
    assert_eq!(first, expected);
    let before = memory();
    let mut times = Vec::<u64>::with_capacity(n);
    app::perf_reset();
    let batch = Instant::now();
    for _ in 0..n {
        let t = Instant::now();
        let val = black_box(eval(black_box(case)));
        times.push(t.elapsed().as_nanos() as u64);
        assert_eq!(val, expected);
    }
    let elapsed = batch.elapsed().as_nanos() as u64;
    let after = memory();
    json!({"first":cold,"ns":times,"batch_ns":elapsed,"answer":expected,"before":before,
           "after":after,"host":app::perf_totals()})
}

fn measure<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let t = Instant::now();
    let out = black_box(f());
    (out, t.elapsed().as_nanos() as u64)
}

fn once(seed: &App, case: &str, detail: bool) -> ([u64; 6], Value) {
    let mut a = seed.clone();
    let msg = match case {
        "digit" => AppMsg::Digit(2),
        "preview" => AppMsg::Digit(3),
        "equal" => AppMsg::Equals,
        "mode" => AppMsg::SetMode("programmer".into()),
        _ => unreachable!(),
    };

    app::perf_reset();
    let (_, on) = measure(|| a.on(black_box(msg)));
    let on_host = if detail {
        app::perf_totals()
    } else {
        Value::Null
    };
    app::perf_reset();
    let (view, fresh) = measure(|| a.view());
    let view_host = if detail {
        app::perf_totals()
    } else {
        Value::Null
    };
    let (el, iced) = measure(|| view.into_iced());
    let (_, drop_iced) = measure(|| drop(el));
    app::perf_reset();
    let (again, cached) = measure(|| a.view());
    let cached_host = if detail {
        app::perf_totals()
    } else {
        Value::Null
    };
    match case {
        "digit" => assert_eq!(a.expr, "2"),
        "preview" => assert_eq!(a.expr, "2+3"),
        "equal" => assert_eq!(a.display, "5"),
        "mode" => assert_eq!(a.mode, "programmer"),
        _ => unreachable!(),
    }
    assert!(a.error.is_empty());
    let checked = if detail {
        let tree = vnode_converter::view_to_vtree(again);
        tree.validate().unwrap();
        json!({"nodes":tree.node_count(),"model":a,"on":on_host,"view":view_host,"cached":cached_host})
    } else {
        Value::Null
    };
    let mut copy = seed.clone();
    let (_, transfer) = measure(|| {
        copy.perf_roundtrip();
        black_box(&copy);
    });
    if detail {
        assert_eq!(json!(copy), json!(seed));
    }
    ([transfer, on, fresh, iced, drop_iced, cached], checked)
}

fn interaction(case: &str, n: usize) -> Value {
    let mut a = App::new();
    if case == "preview" || case == "equal" {
        a.on(AppMsg::Digit(2));
        a.on(AppMsg::Operator("+".into()));
    }
    if case == "equal" {
        a.on(AppMsg::Digit(3));
    }
    let (cold, _) = once(&a, case, false);
    let before = memory();
    let mut samples = Vec::with_capacity(n);
    for _ in 0..n {
        samples.push(once(&a, case, false).0);
    }
    let after = memory();
    let (_, checked) = once(&a, case, true);
    json!({"first":cold,"ns":samples,"before":before,"after":after,"check":checked})
}

pub fn run(case: &str, n: usize, path: &str) {
    // No code in this module is linked into the measured user-facing binaries.
    let r = match case {
        "digit" | "preview" | "equal" | "mode" => interaction(case, n),
        _ => arithmetic(case, n),
    };
    let record = json!({"case":case,"n":n,"result":r});
    fs::write(path, serde_json::to_vec(&record).unwrap()).unwrap();
}
