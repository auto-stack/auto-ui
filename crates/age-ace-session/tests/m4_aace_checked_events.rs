//! PLAN-290（M4 · AGE 会话接入 AACE 受检事件）：真实生产方接入测试。
//!
//! 由 Spark 显式启用：`AUTO_UI_M4_AACE=1`。启用后缺少生产方（工具、Gen1
//! 制备目录、身份文件、AGE 样本）即失败，不静默跳过。未启用时不要求安装
//! 研发工具，用例直接返回（在输出里注明未执行）。
//!
//!   M4CE_TOOL          `m4-checked-events` 可执行件
//!   M4CE_GEN1_DIR      已制备的 Gen1 目录（绝对路径，`ACE_PREPARE_GEN1_COMPILE_ONLY=1`）
//!   M4CE_IDENTITY      `prepare --out` 写出的身份文件
//!   M4CE_AGE_SAMPLE    语言仓 `samples/age-counter/main.at`
//!
//! 输入全部来自测试工程外的文件与命令；本文件不复制语言仓测试模块。

use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ace_core::source::age_component::InitialValue;
use age_ace_session::checked_events::{CheckedIdentity, M4CheckedEvents};
use age_ace_session::AgeSession;

struct Producer {
    tool: PathBuf,
    gen1: PathBuf,
    identity: CheckedIdentity,
    counter: String,
    scratch: PathBuf,
}

impl Drop for Producer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.scratch);
    }
}

/// 未显式启用时返回 `None`；启用后缺任何输入都失败。
fn producer(test: &str) -> Option<Producer> {
    if std::env::var("AUTO_UI_M4_AACE").ok().as_deref() != Some("1") {
        eprintln!("AUTO_UI_M4_AACE is not 1: real AACE producer not exercised ({test})");
        return None;
    }
    let need = |name: &str| -> String {
        std::env::var(name)
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| panic!("AUTO_UI_M4_AACE=1 requires {name}"))
    };
    let tool = PathBuf::from(need("M4CE_TOOL"));
    let gen1 = PathBuf::from(need("M4CE_GEN1_DIR"));
    let identity_file = need("M4CE_IDENTITY");
    assert!(gen1.is_absolute(), "M4CE_GEN1_DIR must be absolute");
    assert!(
        tool.is_file(),
        "M4CE_TOOL is not a file: {}",
        tool.display()
    );
    let unique = format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let scratch = std::env::temp_dir().join(format!("ui290-{test}-{unique}"));
    std::fs::create_dir_all(&scratch).unwrap();
    let sample = need("M4CE_AGE_SAMPLE");
    // 输入来源核对：样本在测试工程之外，不复制语言仓输入。
    let tests_dir = format!("{}/tests/", env!("CARGO_MANIFEST_DIR"));
    assert!(
        !sample.starts_with(&tests_dir),
        "M4CE_AGE_SAMPLE must be outside {tests_dir}"
    );
    let counter = std::fs::read_to_string(&sample).unwrap();
    Some(Producer {
        tool,
        gen1,
        identity: CheckedIdentity::read_file(&identity_file).unwrap(),
        counter,
        scratch,
    })
}

impl Producer {
    fn source(&self, gen1: impl Into<PathBuf>, identity: CheckedIdentity) -> M4CheckedEvents {
        M4CheckedEvents::new(&self.tool, gen1, self.scratch.join("state"), identity)
    }
    fn own(&self) -> M4CheckedEvents {
        self.source(self.gen1.clone(), self.identity.clone())
    }
    /// 生成包身份对调：同名工具、另一份包（错生成包）。
    fn swapped(&self) -> M4CheckedEvents {
        self.source(
            self.gen1.clone(),
            CheckedIdentity {
                compiler: self.identity.package.clone(),
                package: self.identity.compiler.clone(),
            },
        )
    }
    /// Gen1 目录的独立副本（优先硬链接、跨盘回退复制，绝不用软链接），供篡改与禁用。
    fn gen1_copy(&self, name: &str) -> PathBuf {
        fn copy_tree(src: &std::path::Path, dst: &std::path::Path) {
            std::fs::create_dir_all(dst).unwrap();
            for entry in std::fs::read_dir(src).unwrap() {
                let entry = entry.unwrap();
                let from = entry.path();
                let to = dst.join(entry.file_name());
                let ty = entry.file_type().unwrap();
                if ty.is_dir() {
                    copy_tree(&from, &to);
                } else {
                    if std::fs::hard_link(&from, &to).is_err() {
                        std::fs::copy(&from, &to).unwrap();
                    }
                }
            }
        }
        let copy = self.scratch.join(name);
        copy_tree(&self.gen1, &copy);
        copy
    }
}

fn val(s: &AgeSession, idx: usize) -> i32 {
    s.observe().unwrap().components[0].instance_states[0][idx]
}

fn pair(s: &AgeSession) -> (i32, i32) {
    (val(s, 0), val(s, 1))
}

fn pair_of(s: &AgeSession, node: usize, instance: usize) -> Vec<i32> {
    s.observe_component(node).unwrap().instance_states[instance].clone()
}

fn open_checked(p: &Producer, src: &str, instances: usize) -> AgeSession {
    AgeSession::open_checked(src, instances, Vec::new(), Box::new(p.own())).expect("open_checked")
}

fn timed<T>(test: &str, started: Instant, body: impl FnOnce() -> T) -> T {
    let out = body();
    let secs = started.elapsed().as_secs_f64();
    eprintln!("ui290 {test}: {secs:.3}s (profile: dev/test)");
    assert!(
        secs <= 10.0,
        "{test} exceeded the 10s new-case limit: {secs:.3}s"
    );
    out
}

/// 覆盖硬链接副本里的文件：写同目录临时文件再 rename，绝不动原 inode。
fn replace_file(path: &std::path::Path, bytes: &[u8]) {
    let temp = path.with_extension("ui290-tmp");
    std::fs::write(&temp, bytes).unwrap();
    std::fs::rename(&temp, path).unwrap();
}

// ---- V-01 · 输入身份 ----

#[test]
fn ui290_v01_open_binds_checked_result_to_the_running_package() {
    let started = Instant::now();
    let Some(p) = producer("open-binds") else {
        return;
    };
    timed(
        "ui290_v01_open_binds_checked_result_to_the_running_package",
        started,
        || {
            // 同源输入：语言仓 AGE 样本就是 1297 的 Counter。
            assert!(p.counter.contains("Add(int)") && p.counter.contains(".Add(delta) ->"));
            let s = open_checked(&p, &p.counter, 1);
            assert_eq!(s.checked_events(), Some((vec!["Counter".to_owned()], 0)));
            assert_eq!(s.event_backend(), "aace-checked/ace-av");
            assert_eq!(pair(&s), (0, 0));
            // 默认会话不带来源：路径与账面不变。
            let race = AgeSession::open(&p.counter, 1).unwrap();
            assert_eq!(race.checked_events(), None);
            assert_eq!(race.event_backend(), "race/ace-av");
        },
    );
}

#[test]
fn ui290_v01_wrong_producer_identity_or_tampered_package_is_refused() {
    let started = Instant::now();
    let Some(p) = producer("identity") else {
        return;
    };
    timed(
        "ui290_v01_wrong_producer_identity_or_tampered_package_is_refused",
        started,
        || {
            // 错生成包：同名工具、预期身份与制备目录不一致。
            let err = AgeSession::open_checked(&p.counter, 1, Vec::new(), Box::new(p.swapped()))
                .err()
                .unwrap();
            let text = err.join("\n");
            assert!(text.contains("source.session.checked-rejected"), "{text}");
            assert!(text.contains("identity"), "{text}");
            // 替换受检产物：改写 compile.manifest 的包指纹（独立硬链接副本）。
            let copy = p.gen1_copy("gen1-tampered");
            let manifest = std::fs::read_to_string(copy.join("compile.manifest")).unwrap();
            let mut lines: Vec<String> = manifest.lines().map(str::to_owned).collect();
            let lead = lines[0].chars().next().unwrap();
            lines[0] = lines[0].replacen(lead, if lead == '0' { "1" } else { "0" }, 1);
            replace_file(
                &copy.join("compile.manifest"),
                (lines.join("\n") + "\n").as_bytes(),
            );
            let source = p.source(copy, p.identity.clone());
            let err = AgeSession::open_checked(&p.counter, 1, Vec::new(), Box::new(source))
                .err()
                .unwrap();
            let text = err.join("\n");
            // PLAN-1482: 篡改 compile.manifest 在生产方准备清单校验处提前拒绝。
            assert!(text.contains("source.session.checked-failed"), "{text}");
            assert!(text.contains("producer-manifest-refused"), "{text}");
            assert!(text.contains("identity"), "{text}");
        },
    );
}

#[test]
fn ui290_v01_disabled_producer_fails_loudly() {
    let started = Instant::now();
    let Some(p) = producer("disabled") else {
        return;
    };
    timed("ui290_v01_disabled_producer_fails_loudly", started, || {
        let missing = p.scratch.join("no-such-gen1");
        let source = p.source(missing, p.identity.clone());
        let err = AgeSession::open_checked(&p.counter, 1, Vec::new(), Box::new(source))
            .err()
            .unwrap();
        let text = err.join("\n");
        assert!(
            text.contains("source.session.checked-producer-missing"),
            "{text}"
        );
        assert!(text.contains("compile.manifest"), "{text}");
    });
}

// ---- V-02 · 两次发送、目标隔离、拒绝 ----

#[test]
fn ui290_v02_counter_two_checked_sends_reach_7_7_then_12_5() {
    let started = Instant::now();
    let Some(p) = producer("counter") else {
        return;
    };
    timed(
        "ui290_v02_counter_two_checked_sends_reach_7_7_then_12_5",
        started,
        || {
            let mut s = open_checked(&p, &p.counter, 1);
            assert_eq!(s.send_args("Add", &[InitialValue::Int(7)]).unwrap(), 1);
            assert_eq!(pair(&s), (7, 7));
            assert_eq!(s.send_args("Add", &[InitialValue::Int(5)]).unwrap(), 2);
            assert_eq!(pair(&s), (12, 5));
            // 同一正文内连续合法派发只推进 generation()，正文代不动。
            assert_eq!((s.generation(), s.body_generation()), (2, 0));
            assert_eq!(s.checked_events().unwrap().1, 0);
        },
    );
}

#[test]
fn ui290_v02_rejections_are_located_and_leave_state_untouched() {
    let started = Instant::now();
    let Some(p) = producer("reject") else {
        return;
    };
    timed(
        "ui290_v02_rejections_are_located_and_leave_state_untouched",
        started,
        || {
            let mut s = open_checked(&p, &p.counter, 1);
            s.send_args("Add", &[InitialValue::Int(7)]).unwrap();
            let before = (pair(&s), s.generation(), s.body_generation());
            assert_eq!(before, ((7, 7), 1, 0));
            let cases: Vec<(&str, Vec<InitialValue>, &str, &str)> = vec![
                (
                    "Add",
                    vec![InitialValue::Str("7".into())],
                    "checked-type-mismatch",
                    "@app.main[41..44]",
                ),
                ("Add", vec![], "checked-arity", "@app.main[37..45]"),
                (
                    "Add",
                    vec![InitialValue::Int(1), InitialValue::Int(2)],
                    "checked-arity",
                    "@app.main[37..45]",
                ),
                (
                    "add",
                    vec![InitialValue::Int(1)],
                    "checked-message-unknown",
                    "Add, Reset",
                ),
            ];
            for (msg, args, code, located) in cases {
                let err = s
                    .send_args(msg, &args)
                    .err()
                    .unwrap_or_else(|| panic!("{msg} must be refused"));
                let text = err.join("\n");
                assert!(
                    text.contains(&format!("source.session.{code}")),
                    "{msg}: {text}"
                );
                assert!(text.contains(located), "{msg}: {text}");
                assert_eq!(
                    (pair(&s), s.generation(), s.body_generation()),
                    before,
                    "{msg} had an effect"
                );
            }
            // 越界：实例与作者 int（i32）域。
            let err = s
                .send_args_to(1, "Add", &[InitialValue::Int(1)])
                .err()
                .unwrap();
            assert!(
                err[0].contains("source.session.checked-instance-out-of-range"),
                "{err:?}"
            );
            let err = s
                .send_args("Add", &[InitialValue::Int(i64::MAX)])
                .err()
                .unwrap();
            assert!(
                err[0].contains("source.session.checked-int-out-of-range"),
                "{err:?}"
            );
            let err = s
                .send_args_to_component(5, 0, "Add", &[InitialValue::Int(1)])
                .err()
                .unwrap();
            assert!(
                err[0].contains("source.session.checked-target-unknown"),
                "{err:?}"
            );
            assert_eq!((pair(&s), s.generation(), s.body_generation()), before);
        },
    );
}

#[test]
fn ui290_v02_multi_instance_and_component_target_change_only_the_target() {
    let started = Instant::now();
    let Some(p) = producer("targets") else {
        return;
    };
    timed(
        "ui290_v02_multi_instance_and_component_target_change_only_the_target",
        started,
        || {
            let src = r#"
node A {
    msg Msg {
        Set(int)
        Unused(int)
    }
    model { v int = 1 }
    on { .Set(x) -> { .v = x } }
    view { text "a" {} }
}
node B {
    msg Msg { Set(int) }
    model { v int = 2 }
    on { .Set(x) -> { .v = x } }
    view { text "b" {} }
}
"#;
            let modules = vec![("main".to_owned(), src.to_owned())];
            let mut s = AgeSession::open_modules_checked(
                &modules,
                "main",
                2,
                Vec::new(),
                Box::new(p.own()),
            )
            .expect("open_modules_checked");
            assert_eq!(
                s.checked_events(),
                Some((vec!["A".to_owned(), "B".to_owned()], 0))
            );
            // 多实例：只改目标实例。
            s.send_args_to(1, "Set", &[InitialValue::Int(3)]).unwrap();
            assert_eq!(pair_of(&s, 0, 0), vec![1]);
            assert_eq!(pair_of(&s, 0, 1), vec![3]);
            // 组件定向：只改目标组件。
            s.send_args_to_component(1, 0, "Set", &[InitialValue::Int(42)])
                .unwrap();
            assert_eq!(pair_of(&s, 1, 0), vec![42]);
            assert_eq!(pair_of(&s, 0, 0), vec![1]);
            assert_eq!(pair_of(&s, 0, 1), vec![3]);
            // 已声明但没有处理器的消息、越界实例与越界组件：入队前拒绝。
            let err = s
                .send_args("Unused", &[InitialValue::Int(1)])
                .err()
                .unwrap();
            assert!(
                err[0].contains("source.session.checked-handler-missing"),
                "{err:?}"
            );
            assert!(err[0].contains("@app.main["), "{err:?}");
            let err = s
                .send_args_to(2, "Set", &[InitialValue::Int(1)])
                .err()
                .unwrap();
            assert!(
                err[0].contains("source.session.checked-instance-out-of-range"),
                "{err:?}"
            );
            let err = s
                .send_args_to_component(2, 0, "Set", &[InitialValue::Int(1)])
                .err()
                .unwrap();
            assert!(
                err[0].contains("source.session.checked-target-unknown"),
                "{err:?}"
            );
            assert_eq!(s.generation(), 2);
        },
    );
}

// ---- V-03 · 坏编辑、回调失败、恢复、迟到 ----

#[test]
fn ui290_v03_bad_edit_callback_failure_and_recovery_keep_the_old_body_usable() {
    let started = Instant::now();
    let Some(p) = producer("reload") else {
        return;
    };
    timed(
        "ui290_v03_bad_edit_callback_failure_and_recovery_keep_the_old_body_usable",
        started,
        || {
            let mut s = open_checked(&p, &p.counter, 1);
            let old_ticket = s.dispatch_ticket();
            // 坏编辑（进程内编译拒绝）：保留旧正文，诊断照旧定位。
            let bad = p.counter.replace("Add(int)", "Add(str)");
            let err = s
                .update_module_checked("main", &bad, |_| Ok(()))
                .err()
                .unwrap();
            let text = err.join("\n");
            assert!(text.contains("source.type-mismatch"), "{text}");
            // 同名不同签名、进程内编译放行的编辑：由生产方拒绝，定位到作者文件。
            let unchecked_type = p.counter.replace("Add(int)", "Add(text)");
            assert!(
                AgeSession::open(&unchecked_type, 1).is_ok(),
                "the default path admits this edit"
            );
            let err = s
                .update_module_checked("main", &unchecked_type, |_| Ok(()))
                .err()
                .unwrap();
            let text = err.join("\n");
            assert!(text.contains("source.session.checked-rejected"), "{text}");
            assert!(text.contains("source.age.component-unsupported"), "{text}");
            assert!(text.contains("@app.main[180..183]"), "{text}");
            assert_eq!((s.body_generation(), s.checked_events().unwrap().1), (0, 0));
            // 旧版仍可用。
            s.send_args("Add", &[InitialValue::Int(7)]).unwrap();
            assert_eq!(pair(&s), (7, 7));
            // 修复更新：整体替换，受检结果随新正文落代。
            let v2 = p.counter.replace("count int = 0", "count int = 10");
            let (generation, seen) = s
                .update_module_checked("main", &v2, |c| Ok(c.description.components.len()))
                .unwrap();
            assert_eq!((generation, seen), (1, 1));
            assert_eq!(s.checked_events(), Some((vec!["Counter".to_owned()], 1)));
            // 更新按原有语义重放已派发的场景：新初值 10 + 旧派发 7。
            assert_eq!(pair(&s), (17, 7));
            s.send_args("Add", &[InitialValue::Int(2)]).unwrap();
            assert_eq!(pair(&s), (19, 2));
            // 旧代迟到与跨会话的请求不得进入新实例。
            let err = s
                .send_args_with_ticket(old_ticket, 0, "Add", &[InitialValue::Int(100)])
                .err()
                .unwrap();
            assert!(
                err[0].contains("source.session.dispatch-stale-generation"),
                "{err:?}"
            );
            let other =
                AgeSession::open_checked(&p.counter, 1, Vec::new(), Box::new(p.own())).unwrap();
            let err = s
                .send_args_with_ticket(other.dispatch_ticket(), 0, "Add", &[InitialValue::Int(100)])
                .err()
                .unwrap();
            assert!(
                err[0].contains("source.session.dispatch-other-session"),
                "{err:?}"
            );
            assert_eq!(pair(&s), (19, 2));
            // 当前代际的票生效。
            s.send_args_with_ticket(s.dispatch_ticket(), 0, "Add", &[InitialValue::Int(1)])
                .unwrap();
            assert_eq!(pair(&s), (20, 1));
        },
    );
}

#[test]
fn ui290_v03_disabled_producer_refuses_the_update_and_keeps_the_old_body() {
    let started = Instant::now();
    let Some(p) = producer("disabled-update") else {
        return;
    };
    timed(
        "ui290_v03_disabled_producer_refuses_the_update_and_keeps_the_old_body",
        started,
        || {
            // 会话绑定一份私有的生成包副本；打开后禁用它，再提交候选。
            let copy = p.gen1_copy("gen1-private");
            let source = p.source(copy.clone(), p.identity.clone());
            let mut s =
                AgeSession::open_checked(&p.counter, 1, Vec::new(), Box::new(source)).unwrap();
            std::fs::remove_file(copy.join("compile.manifest")).unwrap();
            let v2 = p.counter.replace("count int = 0", "count int = 10");
            let err = s.update_module("main", &v2).err().unwrap();
            assert!(
                err[0].contains("source.session.checked-producer-missing"),
                "{err:?}"
            );
            assert_eq!((s.body_generation(), s.checked_events().unwrap().1), (0, 0));
            // 旧正文的受检结果仍在：发送按旧签名检查并执行。
            assert!(s
                .send_args("Add", &[InitialValue::Int(1), InitialValue::Int(2)])
                .is_err());
            s.send_args("Add", &[InitialValue::Int(7)]).unwrap();
            assert_eq!(pair(&s), (7, 7));
            // 替换受检产物：被篡改的可执行件不产生新结果。
            replace_file(
                &copy.join("compile.manifest"),
                std::fs::read_to_string(p.gen1.join("compile.manifest"))
                    .unwrap()
                    .as_bytes(),
            );
            let mut exe = std::fs::read(p.gen1.join("aac1053-compile.exe")).unwrap();
            let last = exe.len() - 1;
            exe[last] ^= 1;
            replace_file(&copy.join("aac1053-compile.exe"), &exe);
            let err = s.update_module("main", &v2).err().unwrap();
            assert!(err[0].contains("source.session.checked-failed"), "{err:?}");
            assert_eq!(s.body_generation(), 0);
        },
    );
}

#[test]
fn ui290_v03_stopped_session_refuses_sends_and_restart_drops_old_requests() {
    let started = Instant::now();
    let Some(p) = producer("stop") else {
        return;
    };
    timed(
        "ui290_v03_stopped_session_refuses_sends_and_restart_drops_old_requests",
        started,
        || {
            let mut s = open_checked(&p, &p.counter, 1);
            let old_ticket = s.dispatch_ticket();
            s.send_args("Add", &[InitialValue::Int(7)]).unwrap();
            // 回调失败：受检输入通过、宿主检查拒绝，同样不换代、不改可用事件。
            let v2 = p.counter.replace("count int = 0", "count int = 10");
            let err = s
                .update_module_checked("main", &v2, |_| {
                    Err::<(), _>(vec!["host.check.refused".to_owned()])
                })
                .err()
                .unwrap();
            assert_eq!(err, vec!["host.check.refused".to_owned()]);
            assert_eq!((s.body_generation(), s.checked_events().unwrap().1), (0, 0));
            s.stop().unwrap();
            let err = s.send_args("Add", &[InitialValue::Int(1)]).err().unwrap();
            assert!(err[0].contains("source.session.stopped"), "{err:?}");
            assert!(s.update_module("main", &p.counter).err().unwrap()[0]
                .contains("source.session.stopped"));
            assert_eq!(pair(&s), (7, 7));
            // 重开落在新正文代：旧代的票与旧结果作废。
            assert_eq!(s.restart().unwrap(), 1);
            assert_eq!(s.checked_events(), Some((vec!["Counter".to_owned()], 1)));
            let err = s
                .send_args_with_ticket(old_ticket, 0, "Add", &[InitialValue::Int(100)])
                .err()
                .unwrap();
            assert!(
                err[0].contains("source.session.dispatch-stale-generation"),
                "{err:?}"
            );
            s.send_args("Add", &[InitialValue::Int(2)]).unwrap();
            assert_eq!(pair(&s), (2, 2));
        },
    );
}

// ---- V-04 · 同一输入的显式 AACE 与默认 RACE ----

#[test]
fn ui290_v04_same_input_agrees_between_checked_aace_and_default_race() {
    let started = Instant::now();
    let Some(p) = producer("race-vs-aace") else {
        return;
    };
    timed(
        "ui290_v04_same_input_agrees_between_checked_aace_and_default_race",
        started,
        || {
            let mut aace = open_checked(&p, &p.counter, 1);
            let mut race = AgeSession::open(&p.counter, 1).unwrap();
            assert_eq!(
                (aace.event_backend(), race.event_backend()),
                ("aace-checked/ace-av", "race/ace-av")
            );
            let steps: [(&str, Vec<InitialValue>); 4] = [
                ("Reset", vec![]),
                ("Add", vec![InitialValue::Int(7)]),
                ("Add", vec![InitialValue::Int(5)]),
                ("Reset", vec![]),
            ];
            for (msg, args) in &steps {
                assert_eq!(
                    aace.send_args(msg, args).unwrap(),
                    race.send_args(msg, args).unwrap()
                );
                aace.tick(1).unwrap();
                race.tick(1).unwrap();
                assert_eq!(pair(&aace), pair(&race), "{msg}");
            }
            assert_eq!((pair(&aace), pair(&race)), ((1, 0), (1, 0)));
            assert_eq!((aace.generation(), race.generation()), (8, 8));
            // 差异只在拒绝的定位：默认路径照旧拒绝但无作者位置，受检路径给声明范围。
            let race_err = race
                .send_args("Add", &[InitialValue::Str("x".into())])
                .err()
                .unwrap();
            let aace_err = aace
                .send_args("Add", &[InitialValue::Str("x".into())])
                .err()
                .unwrap();
            assert!(!race_err.join("\n").contains("@app.main["), "{race_err:?}");
            assert!(
                aace_err.join("\n").contains("@app.main[41..44]"),
                "{aace_err:?}"
            );
            assert_eq!(pair(&aace), pair(&race));
        },
    );
}
