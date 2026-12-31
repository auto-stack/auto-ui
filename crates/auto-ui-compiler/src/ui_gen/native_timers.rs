//! A Component exposes one periodic subscription. Keep a single bare timer
//! direct; otherwise drive independent per-instance counters through on().
//! AC roots and Rust components share the exact same scheduling code.
use super::*;

struct Timer {
    event: String,
    period: u64,
    guard: Option<String>,
}

#[derive(Default)]
pub(super) struct Schedule {
    entries: Vec<Timer>,
    pulse: Option<u32>,
    secondary: Vec<Timer>,
}

impl RustGenerator {
    fn timer_guard(&self, raw: &str) -> GenResult<String> {
        let expr = raw.trim();
        let (negate, field) = match expr.strip_prefix('!') {
            Some(rest) => ("!", rest.trim()),
            None => ("", expr),
        };
        if matches!(field, "true" | "false") {
            return Ok(format!("{negate}{field}"));
        }
        let path = field.strip_prefix('.').unwrap_or(field);
        let boolean = match path.split_once('.') {
            Some((alias, name)) => {
                self.store_field_rust_type_in(alias, name).as_deref() == Some("bool")
            }
            None => self
                .state_types
                .get(path)
                .or_else(|| self.prop_types.get(path))
                .is_some_and(|ty| ty == "bool"),
        };
        if !boolean {
            return Err(GenError::UnsupportedStmt(format!(
                "timer when {raw:?} must name a boolean model, property or Store field"
            )));
        }
        Ok(format!("{negate}self.{path}"))
    }

    pub(super) fn timer_schedule(&self, widget: &AuraWidget) -> GenResult<Schedule> {
        let mut entries = Vec::new();
        for timer in &widget.timers {
            if self
                .message_variants
                .iter()
                .any(|v| v.name == timer.event && !v.payload.is_empty())
            {
                return Err(GenError::UnsupportedStmt(format!(
                    "timer {} requires a message without arguments",
                    timer.event
                )));
            }
            entries.push(Timer {
                event: timer.event.clone(),
                period: timer.every_ms.clamp(1, u32::MAX as u64),
                guard: timer
                    .when
                    .as_deref()
                    .map(|c| self.timer_guard(c))
                    .transpose()?,
            });
        }
        // A primary Tick keeps its own clock. On desktop roots the mailbox
        // pulse drives all timers, so no second subscription is emitted.
        let mut secondary = Vec::new();
        if let Some(ms) = widget.tick_interval {
            entries.retain(|timer| timer.event != "Tick");
            if !self.pumps_desktop() {
                secondary = std::mem::take(&mut entries);
            }
            entries.insert(0, Timer {
                event: "Tick".into(),
                period: ms.max(1).into(),
                guard: None,
            });
        }
        let pulse = if self.pumps_desktop() {
            // FileDialog, CommandPalette and deferred anchors use a fixed
            // 50 ms clock. Shorter periods may fire twice in one update.
            Some(50)
        } else if entries.len() > 1 || entries.first().is_some_and(|t| t.guard.is_some()) {
            // Use the largest exact common step, bounded by the dialect's
            // 16ms minimum. Remainders handle non-divisible periods.
            let step = entries.iter().fold(0, |mut a, t| {
                let mut b = t.period as u32;
                while b != 0 {
                    (a, b) = (b, a % b);
                }
                a
            });
            Some(step.max(16))
        } else {
            None
        };
        if pulse.is_some()
            && self
                .message_variants
                .iter()
                .any(|v| v.name == "__DesktopPulse")
        {
            return Err(GenError::UnsupportedStmt(
                "reserved timer message __DesktopPulse".into(),
            ));
        }
        Ok(Schedule { entries, pulse, secondary })
    }
}

impl Schedule {
    pub(super) fn subscription(&self) -> Option<(u32, &str)> {
        match self.pulse {
            Some(ms) => Some((ms, "__DesktopPulse")),
            None => self
                .entries
                .first()
                .map(|t| (t.period as u32, t.event.as_str())),
        }
    }

    pub(super) fn extra_timers(&self, msg: &str) -> String {
        if self.secondary.is_empty() {
            return String::new();
        }
        let mut code = format!(
            "    fn extra_timers(&self) -> Vec<(u32, {msg})> {{\n        let mut timers = Vec::new();\n"
        );
        for timer in &self.secondary {
            let push = format!("timers.push(({}u32, {msg}::{}));", timer.period, timer.event);
            if let Some(guard) = &timer.guard {
                code.push_str(&format!("        if {guard} {{ {push} }}\n"));
            } else {
                code.push_str(&format!("        {push}\n"));
            }
        }
        code.push_str("        timers\n    }\n");
        code
    }

    pub(super) fn has_pulse(&self) -> bool {
        self.pulse.is_some()
    }

    pub(super) fn state(&self, init: bool) -> String {
        let n = self.entries.len();
        if !self.has_pulse() || n == 0 {
            return String::new();
        }
        if init {
            format!("            __elapsed_ms: [0; {n}],\n")
        } else {
            format!("    __elapsed_ms: [u64; {n}],\n")
        }
    }

    pub(super) fn dispatch(&self, msg: &str) -> String {
        let Some(step) = self.pulse else {
            return String::new();
        };
        let mut code = String::new();
        for (i, timer) in self.entries.iter().enumerate() {
            let period = timer.period;
            let event = &timer.event;
            // Advance even on a disabled tick. A later enable must not
            // replay skipped events. Read each guard at the time of delivery
            // so earlier handlers (including AC snapshot sync) take effect.
            let send = format!("self.on({msg}::{event});");
            let action = match &timer.guard {
                Some(guard) => format!("if {guard} {{ {send} }}"),
                None => send,
            };
            code.push_str(&format!(
                r#"                self.__elapsed_ms[{i}] += {step};
                while self.__elapsed_ms[{i}] >= {period} {{
                    self.__elapsed_ms[{i}] -= {period};
                    {action}
                }}
"#
            ));
        }
        code
    }
}
