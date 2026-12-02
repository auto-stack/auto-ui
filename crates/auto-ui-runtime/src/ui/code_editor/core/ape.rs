//! APE paints an overlay on the existing editor buffer. A package generation
//! never owns the buffer, caret, or undo stack.
use auto_ape::{
    Catalog, Category, Package, PackageStore, Payload, Provider, Token, MAX_DOCUMENT_BYTES,
};
use cosmic_text::{Attrs, AttrsList, Color, Edit};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::CodeEditorCore;
use crate::ui::code_editor::theme::{CodeEditorTheme, Rgba};

pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(100);

pub(super) fn suffix(lang: &str) -> Option<&str> {
    lang.strip_prefix("ape:")
        .filter(|suffix| suffix.starts_with('.'))
}

#[derive(PartialEq, Eq, Clone)]
struct Stamp {
    generation: u64,
    revision: u64,
}

struct Highlight {
    stamp: Stamp,
    tokens: Vec<Token>,
    line_starts: Vec<usize>,
}

struct Job {
    package: Package,
    stamp: Stamp,
    text: String,
    reply: mpsc::Sender<Option<Highlight>>,
}

#[derive(Default)]
pub(super) struct EditorHighlight {
    pending: Option<(Stamp, Receiver<Option<Highlight>>)>,
    completed: Option<Stamp>,
    visible: Option<Arc<Highlight>>,
}

impl EditorHighlight {
    fn discard_retired(&mut self, catalog: &Catalog) {
        if self
            .pending
            .as_ref()
            .is_some_and(|(stamp, _)| !catalog.is_active(stamp.generation))
        {
            self.pending = None;
        }
        if self
            .completed
            .as_ref()
            .is_some_and(|stamp| !catalog.is_active(stamp.generation))
        {
            self.completed = None;
            self.visible = None;
        }
    }

    fn receive(&mut self, stamp: &Stamp) {
        if let Some((pending, reply)) = self.pending.take() {
            match reply.try_recv() {
                Ok(result) if &pending == stamp => {
                    self.completed = Some(pending);
                    self.visible = result.map(Arc::new);
                }
                Ok(_) | Err(mpsc::TryRecvError::Disconnected) => {}
                Err(mpsc::TryRecvError::Empty) => self.pending = Some((pending, reply)),
            }
        }
    }
}

#[derive(Default, serde::Serialize)]
struct Stats {
    payload_reads: u64,
    activations: u64,
    live_providers: usize,
    source_compiles: u64,
    code_calls: u64,
    last_error: Option<String>,
}

struct Host {
    catalog: Arc<Mutex<Catalog>>,
    jobs: SyncSender<Job>,
    stats: Arc<Mutex<Stats>>,
}

fn host() -> Option<&'static Host> {
    static HOST: OnceLock<Option<Host>> = OnceLock::new();
    HOST.get_or_init(|| {
        let root = std::env::var_os("AUTO_APE_ROOT")?;
        let store = PackageStore::new(root);
        let (jobs, queue) = mpsc::sync_channel(8);
        let catalog = Arc::new(Mutex::new(Catalog::default()));
        let stats = Arc::new(Mutex::new(Stats::default()));
        let published = catalog.clone();
        let counters = stats.clone();
        std::thread::Builder::new()
            .name("auto-ape".into())
            .spawn(move || {
                serve(store, &published, &counters, queue);
            })
            .ok()?;
        Some(Host {
            catalog,
            jobs,
            stats,
        })
    })
    .as_ref()
}

fn line_starts(text: &str) -> Vec<usize> {
    cosmic_text::LineIter::new(text)
        .map(|(content, _)| content.start)
        .collect()
}

fn serve(
    store: PackageStore,
    published: &Mutex<Catalog>,
    counters: &Mutex<Stats>,
    queue: Receiver<Job>,
) {
    let mut catalog = Catalog::default();
    let mut providers = HashMap::<u64, Option<Provider>>::new();
    let mut next_poll = Instant::now();
    loop {
        let now = Instant::now();
        if now >= next_poll {
            if let Ok(new) = store.catalog() {
                if new.revision() != catalog.revision() {
                    providers.retain(|generation, _| new.is_active(*generation));
                    counters.lock().unwrap().live_providers = providers
                        .values()
                        .filter(|provider| provider.is_some())
                        .count();
                    *published.lock().unwrap() = new.clone();
                    // Inactive tabs may never draw another frame. Release
                    // their stale result and reply channel on publication.
                    for editor in super::CODE_EDITORS.lock().unwrap().values() {
                        editor.ape.lock().unwrap().discard_retired(&new);
                    }
                    catalog = new;
                }
            }
            next_poll = now + POLL_INTERVAL;
        }
        let job = match queue.recv_timeout(next_poll.saturating_duration_since(Instant::now())) {
            Ok(job) => job,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if !catalog.is_active(job.stamp.generation) {
            let _ = job.reply.send(None);
            continue;
        }
        let provider = providers.entry(job.stamp.generation).or_insert_with(|| {
            counters.lock().unwrap().payload_reads += 1;
            let result = store.read_payload(&job.package).and_then(|bytes| {
                if job.package.payload() == Payload::Source {
                    counters.lock().unwrap().source_compiles += 1;
                }
                Provider::prepare(job.package.payload(), &bytes)
            });
            match result {
                Ok(provider) => {
                    let mut stats = counters.lock().unwrap();
                    stats.activations += 1;
                    stats.live_providers += 1;
                    Some(provider)
                }
                Err(error) => {
                    counters.lock().unwrap().last_error = Some(error.to_string());
                    eprintln!("{error}");
                    None
                }
            }
        });
        let result = provider.as_ref().and_then(|provider| {
            if job.package.payload() != Payload::Resource {
                counters.lock().unwrap().code_calls += 1;
            }
            match provider.highlight(&job.text) {
                Ok(tokens) => Some(Highlight {
                    stamp: job.stamp,
                    tokens,
                    line_starts: line_starts(&job.text),
                }),
                Err(error) => {
                    counters.lock().unwrap().last_error = Some(error.to_string());
                    eprintln!("{error}");
                    None
                }
            }
        });
        let _ = job.reply.send(result);
    }
}

impl CodeEditorCore {
    pub(crate) fn ape_redraw_interval(&self) -> Option<Duration> {
        host()?;
        suffix(&self.config().lang).map(|_| POLL_INTERVAL)
    }

    fn current_ape_route(&self, suffix: &str) -> Option<(Package, Stamp)> {
        let catalog = host()?.catalog.lock().unwrap();
        let (package, generation) = catalog.select(suffix).ok()??;
        Some((
            package.clone(),
            Stamp {
                generation,
                revision: self.revision(),
            },
        ))
    }

    pub(super) fn ape_frame(&self, lang: &str) -> Option<Overlay> {
        let suffix = suffix(lang)?;
        let host = host()?;
        let mut editor = self.ape.lock().unwrap();
        let Some((package, stamp)) = self.current_ape_route(suffix) else {
            *editor = EditorHighlight::default();
            return Some(Overlay(None));
        };
        editor.receive(&stamp);
        if editor.pending.is_none() && editor.completed.as_ref() != Some(&stamp) {
            let snapshot = self.doc_snapshot();
            if snapshot.len_bytes() > MAX_DOCUMENT_BYTES {
                editor.completed = Some(stamp.clone());
                editor.visible = None;
            } else {
                let (reply, receive) = mpsc::channel();
                let job = Job {
                    package,
                    stamp: stamp.clone(),
                    text: self.text(),
                    reply,
                };
                if host.jobs.try_send(job).is_ok() {
                    editor.pending = Some((stamp.clone(), receive));
                }
            }
        }
        Some(Overlay(
            editor
                .visible
                .as_ref()
                .filter(|shown| shown.stamp == stamp)
                .cloned(),
        ))
    }

    pub(crate) fn ape_probe(&self) -> serde_json::Value {
        let overlay = self.ape.lock().unwrap();
        let visible = overlay.visible.clone();
        drop(overlay);
        let visible = visible.as_ref();
        let catalog = host().map(|host| host.catalog.lock().unwrap().revision());
        let stats = host().map(|host| serde_json::to_value(&*host.stats.lock().unwrap()).unwrap());
        serde_json::json!({
            "catalog": catalog,
            "generation": visible.map(|value| value.stamp.generation),
            "revision": self.revision(),
            "selected": self.editor_lock().copy_selection().map_or(0, |text| text.chars().count()),
            "text": if self.doc_snapshot().len_bytes() <= 4096 { Some(self.text()) } else { None },
            "tokens": visible.map(|value| &value.tokens),
            "stats": stats
        })
    }
}

pub(super) struct Overlay(Option<Arc<Highlight>>);

impl Overlay {
    pub(super) fn attrs(&self, line: usize, len: usize, theme: &CodeEditorTheme) -> AttrsList {
        let attrs = Attrs::new();
        let mut result = AttrsList::new(&attrs);
        let Some(highlight) = self.0.as_ref() else {
            return result;
        };
        let Some(&first) = highlight.line_starts.get(line) else {
            return result;
        };
        let last = first + len;
        let start = highlight.tokens.partition_point(|token| token.end <= first);
        for token in highlight.tokens[start..]
            .iter()
            .take_while(|token| token.start < last)
        {
            let color = match token.category {
                Category::Keyword => theme.syntax.keyword,
                Category::Constant => theme.syntax.constant,
                Category::Number => theme.syntax.number,
                Category::String => theme.syntax.string,
                Category::Comment => theme.syntax.comment,
            };
            let Rgba { r, g, b, a } = color;
            let channel = |value: f32| (value * 255.0).round() as u8;
            let color = Color::rgba(channel(r), channel(g), channel(b), channel(a));
            result.add_span(
                (token.start.max(first) - first)..(token.end.min(last) - first),
                &attrs.clone().color(color),
            );
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_coordinates_follow_editor_line_endings() {
        let text = "é = true\rβ = true\r\ntrue";
        let rules = br#"[{"word":"true","category":"constant"}]"#;
        let provider = Provider::prepare(Payload::Resource, rules).unwrap();
        let tokens = provider.highlight(text).unwrap();
        let highlight = Highlight {
            stamp: Stamp {
                generation: 1,
                revision: 1,
            },
            line_starts: line_starts(text),
            tokens,
        };
        let overlay = Overlay(Some(Arc::new(highlight)));
        let theme = crate::ui::code_editor::theme::current_theme();
        for (row, width, span) in [(0, 9, 5..9), (1, 9, 5..9), (2, 4, 0..4)] {
            let attrs = overlay.attrs(row, width, &theme);
            let spans: Vec<_> = attrs.spans_iter().map(|(range, _)| range.clone()).collect();
            assert_eq!(spans, [span], "row {row} of mixed line endings");
        }
    }

    #[test]
    fn queued_documents_share_one_prepared_provider() {
        use std::fs;
        let directory = tempfile::tempdir().unwrap();
        let declaration = directory.path().join("plugin.at");
        let resource = directory.path().join("syntax.json");
        let distribution = directory.path().join("package");
        fs::write(
            &declaration,
            r#"{
            schema: "ape.plugin/v1"
            id: "toml"
            version: "1"
            language: "toml"
            suffix: ".toml"
            point: "editor.syntax/v1"
            payload: "resource"
        }"#,
        )
        .unwrap();
        fs::write(&resource, br#"[{"word":"true","category":"constant"}]"#).unwrap();
        auto_ape::store::pack(&declaration, &resource, &distribution).unwrap();
        let store = PackageStore::new(directory.path().join("installed"));
        let catalog = store
            .apply(0, auto_ape::Command::Install(&distribution))
            .unwrap();
        let (package, generation) = catalog.select(".toml").unwrap().unwrap();
        let (send, queue) = mpsc::sync_channel(2);
        let mut replies = Vec::new();
        for text in ["true", "é = true"] {
            let (reply, result) = mpsc::channel();
            send.send(Job {
                package: package.clone(),
                stamp: Stamp {
                    generation,
                    revision: 1,
                },
                text: text.into(),
                reply,
            })
            .unwrap();
            replies.push(result);
        }
        drop(send);
        let counters = Mutex::new(Stats::default());
        serve(store, &Mutex::new(Catalog::default()), &counters, queue);
        for (result, start) in replies.into_iter().zip([0, 5]) {
            assert_eq!(
                result.recv().unwrap().unwrap().tokens,
                [Token {
                    start,
                    end: start + 4,
                    category: Category::Constant
                }]
            );
        }
        let counters = counters.into_inner().unwrap();
        assert_eq!((counters.payload_reads, counters.activations), (1, 1));
    }

    #[test]
    fn stale_worker_replies_cannot_become_visible_after_update_or_edit() {
        let current = Stamp {
            generation: 3,
            revision: 5,
        };
        let mut editor = EditorHighlight::default();
        for (generation, revision, accepted) in [(1, 5, false), (3, 4, false), (3, 5, true)] {
            let stamp = Stamp {
                generation,
                revision,
            };
            let (sender, reply) = mpsc::channel();
            sender
                .send(Some(Highlight {
                    stamp: stamp.clone(),
                    tokens: vec![],
                    line_starts: vec![0],
                }))
                .unwrap();
            editor.pending = Some((stamp, reply));
            editor.receive(&current);
            assert_eq!(editor.visible.is_some(), accepted);
            assert!(editor.pending.is_none());
        }
        let (sender, reply) = mpsc::channel();
        editor.pending = Some((current, reply));
        editor.discard_retired(&Catalog::default());
        assert!(editor.completed.is_none() && editor.visible.is_none());
        assert!(
            sender.send(None).is_err(),
            "retired replies have no receiver"
        );
    }
}
