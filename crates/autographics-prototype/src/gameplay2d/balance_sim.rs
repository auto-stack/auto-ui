//! Phase 13 Numerical Balance & Commercial Simulation Core (`D-2D-43` .. `D-2D-46`):
//! - Parameterized progression & economy curves (`BalanceCurve2d`).
//! - Zero-dependency RFC-4180 CSV/TSV <-> JSON bidirectional `BalanceTable2d` with schema validation.
//! - Deterministic SplitMix64 1,000+ trial headless Combat Monte Carlo (`run_combat_monte_carlo`).
//! - 30-day daily Economy inflow/sink simulator with inflation & bankruptcy alerts (`run_economy_sim`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::gameplay2d::{resolve_damage, DamageRequest, StatBlock2d};

// ---------------------------------------------------------------------------
// D-2D-43: Progression & Economy Curves
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CurveFormula {
    Linear { base: f32, slope: f32 },
    Power { base: f32, coeff: f32, exponent: f32 },
    Exponential { base: f32, growth: f32 },
    Logarithmic { base: f32, scale: f32 },
    Piecewise { points: Vec<[f32; 2]> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BalanceCurve2d {
    pub id: String,
    pub name: String,
    #[serde(default = "default_one_f32")]
    pub x_min: f32,
    #[serde(default = "default_thirty_f32")]
    pub x_max: f32,
    pub formula: CurveFormula,
    #[serde(default = "default_true")]
    pub monotonic_non_decreasing: bool,
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_thirty_f32() -> f32 {
    30.0
}

fn default_true() -> bool {
    true
}

impl BalanceCurve2d {
    pub fn evaluate(&self, x: f32) -> f32 {
        let cx = x.clamp(self.x_min.min(self.x_max), self.x_max.max(self.x_min));
        match &self.formula {
            CurveFormula::Linear { base, slope } => base + slope * cx,
            CurveFormula::Power {
                base,
                coeff,
                exponent,
            } => base + coeff * cx.max(0.0).powf(*exponent),
            CurveFormula::Exponential { base, growth } => base * growth.max(0.0001).powf(cx - self.x_min),
            CurveFormula::Logarithmic { base, scale } => base + scale * (1.0 + cx.max(0.0)).ln(),
            CurveFormula::Piecewise { points } => {
                if points.is_empty() {
                    return 0.0;
                }
                if cx <= points[0][0] {
                    return points[0][1];
                }
                for w in points.windows(2) {
                    let [x0, y0] = w[0];
                    let [x1, y1] = w[1];
                    if cx <= x1 {
                        let span = (x1 - x0).abs().max(1e-6);
                        let t = ((cx - x0) / span).clamp(0.0, 1.0);
                        return y0 + (y1 - y0) * t;
                    }
                }
                points.last().map(|p| p[1]).unwrap_or(0.0)
            }
        }
    }

    pub fn sample_series(&self, steps: usize) -> Vec<[f32; 2]> {
        let n = steps.max(2);
        let lo = self.x_min.min(self.x_max);
        let hi = self.x_max.max(self.x_min);
        let span = hi - lo;
        (0..n)
            .map(|i| {
                let t = i as f32 / (n - 1) as f32;
                let x = lo + span * t;
                [x, self.evaluate(x)]
            })
            .collect()
    }

    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if self.x_max <= self.x_min {
            issues.push(format!("curve '{}' invalid range [{}..{}]", self.id, self.x_min, self.x_max));
        }
        if let CurveFormula::Piecewise { points } = &self.formula {
            if points.len() < 2 {
                issues.push(format!("curve '{}' piecewise needs >= 2 points", self.id));
            }
            for w in points.windows(2) {
                if w[1][0] < w[0][0] {
                    issues.push(format!("curve '{}' piecewise x coordinates must increase", self.id));
                    break;
                }
            }
        }
        let samples = self.sample_series(16);
        for [x, y] in &samples {
            if !x.is_finite() || !y.is_finite() {
                issues.push(format!("curve '{}' non-finite output at x={x}", self.id));
                break;
            }
        }
        if self.monotonic_non_decreasing {
            for w in samples.windows(2) {
                if w[1][1] + 1e-4 < w[0][1] {
                    issues.push(format!(
                        "curve '{}' violates monotonic_non_decreasing ({:.2} -> {:.2} at x={:.2})",
                        self.id, w[0][1], w[1][1], w[1][0]
                    ));
                    break;
                }
            }
        }
        issues
    }
}

// ---------------------------------------------------------------------------
// D-2D-44: Zero-Dependency RFC-4180 CSV/TSV <-> JSON Bidirectional Sync
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BalanceFieldType {
    Int,
    Float,
    Bool,
    Str,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BalanceColumnSchema {
    pub name: String,
    pub field_type: BalanceFieldType,
    #[serde(default = "default_true")]
    pub required: bool,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub allowed_values: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BalanceTableSchema {
    #[serde(default)]
    pub primary_key: Option<String>,
    #[serde(default)]
    pub columns: Vec<BalanceColumnSchema>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BalanceTable2d {
    pub id: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

fn parse_delimited_records(input: &str, sep: char) -> Result<Vec<Vec<String>>, String> {
    let mut records = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.is_empty() {
            in_quotes = true;
        } else if c == sep {
            row.push(std::mem::take(&mut field));
        } else if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            if row.iter().any(|cell| !cell.is_empty()) {
                records.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            if row.iter().any(|cell| !cell.is_empty()) {
                records.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else {
            field.push(c);
        }
    }
    if in_quotes {
        return Err("unterminated quoted CSV field".into());
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        if row.iter().any(|cell| !cell.is_empty()) {
            records.push(row);
        }
    }
    Ok(records)
}

fn format_csv_cell(val: &str, sep: char) -> String {
    if val.contains(sep) || val.contains('"') || val.contains('\n') || val.contains('\r') {
        let esc = val.replace('"', "\"\"");
        format!("\"{esc}\"")
    } else {
        val.to_string()
    }
}

impl BalanceTable2d {
    pub fn from_csv(id: impl Into<String>, raw: &str) -> Result<Self, String> {
        Self::from_delimited(id, raw, ',')
    }

    pub fn from_delimited(id: impl Into<String>, raw: &str, sep: char) -> Result<Self, String> {
        let recs = parse_delimited_records(raw.trim_start_matches('\u{feff}'), sep)?;
        let Some((hdr, body)) = recs.split_first() else {
            return Err("CSV input has no header row".into());
        };
        let headers: Vec<String> = hdr.iter().map(|s| s.trim().to_string()).collect();
        let rows = body
            .iter()
            .map(|r| {
                let mut padded = r.iter().map(|s| s.trim().to_string()).collect::<Vec<_>>();
                padded.resize(headers.len(), String::new());
                padded.truncate(headers.len());
                padded
            })
            .collect();
        Ok(Self {
            id: id.into(),
            headers,
            rows,
        })
    }

    pub fn to_csv(&self) -> String {
        self.to_delimited(',')
    }

    pub fn to_delimited(&self, sep: char) -> String {
        let mut lines = Vec::with_capacity(self.rows.len() + 1);
        lines.push(
            self.headers
                .iter()
                .map(|h| format_csv_cell(h, sep))
                .collect::<Vec<_>>()
                .join(&sep.to_string()),
        );
        for row in &self.rows {
            lines.push(
                (0..self.headers.len())
                    .map(|i| format_csv_cell(row.get(i).map(String::as_str).unwrap_or(""), sep))
                    .collect::<Vec<_>>()
                    .join(&sep.to_string()),
            );
        }
        lines.join("\n") + "\n"
    }

    pub fn to_json_records(&self, schema: &BalanceTableSchema) -> Vec<serde_json::Value> {
        let col_map: BTreeMap<&str, &BalanceColumnSchema> = schema
            .columns
            .iter()
            .map(|c| (c.name.as_str(), c))
            .collect();
        self.rows
            .iter()
            .map(|row| {
                let mut obj = serde_json::Map::new();
                for (i, hdr) in self.headers.iter().enumerate() {
                    let raw = row.get(i).map(String::as_str).unwrap_or("");
                    let val = match col_map.get(hdr.as_str()).map(|c| c.field_type) {
                        Some(BalanceFieldType::Int) => raw
                            .parse::<i64>()
                            .map(serde_json::Value::from)
                            .unwrap_or_else(|_| serde_json::Value::String(raw.to_string())),
                        Some(BalanceFieldType::Float) => raw
                            .parse::<f64>()
                            .ok()
                            .and_then(serde_json::Number::from_f64)
                            .map(serde_json::Value::Number)
                            .unwrap_or_else(| | serde_json::Value::String(raw.to_string())),
                        Some(BalanceFieldType::Bool) => match raw.to_ascii_lowercase().as_str() {
                            "true" | "1" | "yes" => serde_json::Value::Bool(true),
                            "false" | "0" | "no" => serde_json::Value::Bool(false),
                            _ => serde_json::Value::String(raw.to_string()),
                        },
                        _ => serde_json::Value::String(raw.to_string()),
                    };
                    obj.insert(hdr.clone(), val);
                }
                serde_json::Value::Object(obj)
            })
            .collect()
    }

    pub fn from_json_records(
        id: impl Into<String>,
        records: &[serde_json::Value],
        headers: Vec<String>,
    ) -> Result<Self, String> {
        if headers.is_empty() {
            return Err("from_json_records requires non-empty headers".into());
        }
        let mut rows = Vec::with_capacity(records.len());
        for rec in records {
            let Some(obj) = rec.as_object() else {
                return Err("JSON record must be an object".into());
            };
            let mut row = Vec::with_capacity(headers.len());
            for h in &headers {
                let s = match obj.get(h) {
                    None | Some(serde_json::Value::Null) => String::new(),
                    Some(serde_json::Value::String(st)) => st.clone(),
                    Some(serde_json::Value::Bool(b)) => b.to_string(),
                    Some(serde_json::Value::Number(n)) => n.to_string(),
                    Some(other) => other.to_string(),
                };
                row.push(s);
            }
            rows.push(row);
        }
        Ok(Self {
            id: id.into(),
            headers,
            rows,
        })
    }

    pub fn validate(&self, schema: &BalanceTableSchema) -> Vec<String> {
        let mut issues = Vec::new();
        let hdr_idx: BTreeMap<&str, usize> = self
            .headers
            .iter()
            .enumerate()
            .map(|(i, h)| (h.as_str(), i))
            .collect();

        for col in &schema.columns {
            if col.required && !hdr_idx.contains_key(col.name.as_str()) {
                issues.push(format!("table '{}' missing required column '{}'", self.id, col.name));
            }
        }
        let pk_idx = schema
            .primary_key
            .as_deref()
            .and_then(|pk| hdr_idx.get(pk).copied());
        if let Some(pk) = &schema.primary_key {
            if pk_idx.is_none() {
                issues.push(format!("table '{}' missing primary_key column '{}'", self.id, pk));
            }
        }

        let mut seen_pks = BTreeSet::new();
        for (r_idx, row) in self.rows.iter().enumerate() {
            if let Some(pi) = pk_idx {
                let pk_val = row.get(pi).map(String::as_str).unwrap_or("");
                if pk_val.is_empty() {
                    issues.push(format!("table '{}' row {} has empty primary key", self.id, r_idx));
                } else if !seen_pks.insert(pk_val.to_string()) {
                    issues.push(format!("table '{}' duplicate primary key '{}'", self.id, pk_val));
                }
            }
            for col in &schema.columns {
                let Some(&ci) = hdr_idx.get(col.name.as_str()) else {
                    continue;
                };
                let cell = row.get(ci).map(String::as_str).unwrap_or("");
                if cell.is_empty() {
                    if col.required {
                        issues.push(format!(
                            "table '{}' row {} col '{}' is empty",
                            self.id, r_idx, col.name
                        ));
                    }
                    continue;
                }
                match col.field_type {
                    BalanceFieldType::Int => match cell.parse::<i64>() {
                        Ok(v) => {
                            let vf = v as f64;
                            if col.min.is_some_and(|m| vf < m) || col.max.is_some_and(|m| vf > m) {
                                issues.push(format!(
                                    "table '{}' row {} col '{}'={} out of range [{:?}..{:?}]",
                                    self.id, r_idx, col.name, v, col.min, col.max
                                ));
                            }
                        }
                        Err(_) => issues.push(format!(
                            "table '{}' row {} col '{}' invalid int '{}'",
                            self.id, r_idx, col.name, cell
                        )),
                    },
                    BalanceFieldType::Float => match cell.parse::<f64>() {
                        Ok(v) if v.is_finite() => {
                            if col.min.is_some_and(|m| v < m) || col.max.is_some_and(|m| v > m) {
                                issues.push(format!(
                                    "table '{}' row {} col '{}'={} out of range [{:?}..{:?}]",
                                    self.id, r_idx, col.name, v, col.min, col.max
                                ));
                            }
                        }
                        _ => issues.push(format!(
                            "table '{}' row {} col '{}' invalid float '{}'",
                            self.id, r_idx, col.name, cell
                        )),
                    },
                    BalanceFieldType::Bool => {
                        let lc = cell.to_ascii_lowercase();
                        if !matches!(lc.as_str(), "true" | "false" | "1" | "0" | "yes" | "no") {
                            issues.push(format!(
                                "table '{}' row {} col '{}' invalid bool '{}'",
                                self.id, r_idx, col.name, cell
                            ));
                        }
                    }
                    BalanceFieldType::Str => {}
                }
                if !col.allowed_values.is_empty() && !col.allowed_values.iter().any(|a| a == cell) {
                    issues.push(format!(
                        "table '{}' row {} col '{}'='{}' not in allowlist {:?}",
                        self.id, r_idx, col.name, cell, col.allowed_values
                    ));
                }
            }
        }
        issues
    }
}

// ---------------------------------------------------------------------------
// D-2D-45: Deterministic Headless Combat Monte Carlo Simulator
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CombatSimActor {
    pub name: String,
    pub stats: StatBlock2d,
    #[serde(default = "default_base_dmg")]
    pub base_damage: i32,
    #[serde(default = "default_atk_interval")]
    pub attack_interval_sec: f32,
    #[serde(default = "default_poise_dmg")]
    pub posture_damage: f32,
}

fn default_base_dmg() -> i32 {
    12
}

fn default_atk_interval() -> f32 {
    0.85
}

fn default_poise_dmg() -> f32 {
    18.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CombatSimConfig {
    pub id: String,
    pub player: CombatSimActor,
    pub enemy: CombatSimActor,
    #[serde(default = "default_trials")]
    pub trials: u32,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default = "default_max_dur")]
    pub max_duration_sec: f32,
    #[serde(default = "default_target_wr")]
    pub target_win_rate_range: [f32; 2],
    #[serde(default = "default_target_ttk")]
    pub target_ttk_range: [f32; 2],
}

fn default_trials() -> u32 {
    1000
}

fn default_seed() -> u64 {
    20261217
}

fn default_max_dur() -> f32 {
    90.0
}

fn default_target_wr() -> [f32; 2] {
    [0.55, 0.92]
}

fn default_target_ttk() -> [f32; 2] {
    [4.0, 28.0]
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CombatSimReport {
    pub id: String,
    pub trials: u32,
    pub wins: u32,
    pub win_rate: f32,
    pub avg_ttk_sec: f32,
    pub p50_ttk_sec: f32,
    pub p95_ttk_sec: f32,
    pub avg_player_hp_remaining_pct: f32,
    pub avg_dps: f32,
    pub crit_ratio: f32,
    pub ttk_histogram: [u32; 6],
    pub alerts: Vec<String>,
}

fn splitmix64_step(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

pub fn run_combat_monte_carlo(cfg: &CombatSimConfig) -> CombatSimReport {
    let trials = cfg.trials.clamp(1, 50_000);
    let p_dt = cfg.player.attack_interval_sec.max(0.05);
    let e_dt = cfg.enemy.attack_interval_sec.max(0.05);
    let max_t = cfg.max_duration_sec.max(1.0);
    let mut prng = cfg.seed ^ 0xA5A5_5A5A_1234_5678;

    let mut wins = 0u32;
    let mut ttks = Vec::with_capacity(trials as usize);
    let mut hp_rem_sum = 0.0f64;
    let mut dmg_sum = 0.0f64;
    let mut time_sum = 0.0f64;
    let mut total_hits = 0u64;
    let mut crit_hits = 0u64;
    let mut hist = [0u32; 6];

    for _ in 0..trials {
        let mut php = cfg.player.stats.max_hp.max(1);
        let mut ehp = cfg.enemy.stats.max_hp.max(1);
        let mut epoise = cfg.enemy.stats.poise_max.max(1.0);
        let mut p_next = p_dt * 0.5;
        let mut e_next = e_dt * 0.8;
        let mut t = 0.0f32;
        let mut e_stagger_rem = 0.0f32;
        let mut trial_dmg = 0.0f64;

        while php > 0 && ehp > 0 && t < max_t {
            if p_next <= e_next {
                let step = (p_next - t).max(0.0);
                t = p_next;
                e_stagger_rem = (e_stagger_rem - step).max(0.0);
                let roll = splitmix64_step(&mut prng);
                let is_stag = e_stagger_rem > 0.0;
                let res = resolve_damage(&DamageRequest {
                    attacker: &cfg.player.stats,
                    defender: &cfg.enemy.stats,
                    base_damage: cfg.player.base_damage,
                    posture_damage: cfg.player.posture_damage,
                    is_elemental: false,
                    is_staggered: is_stag,
                    roll_seed: roll,
                });
                ehp -= res.final_damage;
                trial_dmg += f64::from(res.final_damage);
                total_hits += 1;
                if res.is_crit {
                    crit_hits += 1;
                }
                epoise -= res.posture_damage;
                if epoise <= 0.0 && ehp > 0 {
                    e_stagger_rem = 1.4;
                    epoise = cfg.enemy.stats.poise_max.max(1.0);
                }
                p_next += p_dt;
            } else {
                let step = (e_next - t).max(0.0);
                t = e_next;
                e_stagger_rem = (e_stagger_rem - step).max(0.0);
                if e_stagger_rem <= 0.0 {
                    let roll = splitmix64_step(&mut prng);
                    let res = resolve_damage(&DamageRequest {
                        attacker: &cfg.enemy.stats,
                        defender: &cfg.player.stats,
                        base_damage: cfg.enemy.base_damage,
                        posture_damage: cfg.enemy.posture_damage,
                        is_elemental: false,
                        is_staggered: false,
                        roll_seed: roll,
                    });
                    php -= res.final_damage;
                }
                e_next += e_dt;
            }
        }

        let won = ehp <= 0 && php > 0;
        if won {
            wins += 1;
        }
        hp_rem_sum += (php.max(0) as f64 / f64::from(cfg.player.stats.max_hp.max(1))).clamp(0.0, 1.0);
        dmg_sum += trial_dmg;
        time_sum += f64::from(t.max(0.05));
        ttks.push(t);
        let bucket = match t {
            x if x < 4.0 => 0,
            x if x < 8.0 => 1,
            x if x < 14.0 => 2,
            x if x < 22.0 => 3,
            x if x < 35.0 => 4,
            _ => 5,
        };
        hist[bucket] += 1;
    }

    ttks.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = ttks.len() as f32;
    let avg_ttk_sec = ttks.iter().sum::<f32>() / n;
    let p50_ttk_sec = ttks[(ttks.len() / 2).min(ttks.len() - 1)];
    let p95_ttk_sec = ttks[((ttks.len() * 95) / 100).min(ttks.len() - 1)];
    let win_rate = wins as f32 / trials as f32;
    let avg_player_hp_remaining_pct = (hp_rem_sum / f64::from(trials)) as f32;
    let avg_dps = (dmg_sum / time_sum.max(1e-4)) as f32;
    let crit_ratio = if total_hits > 0 {
        crit_hits as f32 / total_hits as f32
    } else {
        0.0
    };

    let mut alerts = Vec::new();
    let [wr_lo, wr_hi] = cfg.target_win_rate_range;
    if win_rate < wr_lo {
        alerts.push(format!("LOW_WIN_RATE_ALERT ({:.1}% < {:.1}%)", win_rate * 100.0, wr_lo * 100.0));
    } else if win_rate > wr_hi {
        alerts.push(format!("TRIVIAL_WIN_RATE_ALERT ({:.1}% > {:.1}%)", win_rate * 100.0, wr_hi * 100.0));
    }
    let [ttk_lo, ttk_hi] = cfg.target_ttk_range;
    if avg_ttk_sec < ttk_lo {
        alerts.push(format!("FAST_TTK_ALERT ({avg_ttk_sec:.2}s < {ttk_lo:.2}s)"));
    } else if avg_ttk_sec > ttk_hi {
        alerts.push(format!("SLOW_TTK_ALERT ({avg_ttk_sec:.2}s > {ttk_hi:.2}s)"));
    }

    CombatSimReport {
        id: cfg.id.clone(),
        trials,
        wins,
        win_rate,
        avg_ttk_sec,
        p50_ttk_sec,
        p95_ttk_sec,
        avg_player_hp_remaining_pct,
        avg_dps,
        crit_ratio,
        ttk_histogram: hist,
        alerts,
    }
}

// ---------------------------------------------------------------------------
// D-2D-46: 30-Day Economy Flow & Inflation Simulator
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EconomySourceSink {
    pub id: String,
    pub label: String,
    pub is_inflow: bool,
    pub daily_base: f32,
    #[serde(default)]
    pub daily_linear_growth: f32,
    #[serde(default)]
    pub curve_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EconomySimConfig {
    pub id: String,
    #[serde(default = "default_days")]
    pub days: u32,
    #[serde(default = "default_start_gold")]
    pub starting_gold: f32,
    #[serde(default)]
    pub flows: Vec<EconomySourceSink>,
    #[serde(default = "default_infl_mult")]
    pub inflation_peak_multiplier: f32,
    #[serde(default)]
    pub deflation_floor_gold: f32,
    #[serde(default = "default_max_sink_ratio")]
    pub min_sink_ratio: f32,
}

fn default_days() -> u32 {
    30
}

fn default_start_gold() -> f32 {
    500.0
}

fn default_infl_mult() -> f32 {
    8.0
}

fn default_max_sink_ratio() -> f32 {
    0.25
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EconomyDaySample {
    pub day: u32,
    pub inflow: f32,
    pub outflow: f32,
    pub gold: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EconomySimReport {
    pub id: String,
    pub days: u32,
    pub final_gold: f32,
    pub peak_gold: f32,
    pub min_gold: f32,
    pub total_inflow: f32,
    pub total_outflow: f32,
    pub net_sink_ratio: f32,
    pub daily_series: Vec<EconomyDaySample>,
    pub alerts: Vec<String>,
}

pub fn run_economy_sim(
    cfg: &EconomySimConfig,
    curves: &BTreeMap<String, BalanceCurve2d>,
) -> EconomySimReport {
    let days = cfg.days.clamp(1, 365);
    let mut gold = cfg.starting_gold.max(0.0);
    let mut peak = gold;
    let mut min_g = gold;
    let mut total_in = 0.0f32;
    let mut total_out = 0.0f32;
    let mut series = Vec::with_capacity(days as usize);
    let mut broke_days = 0u32;

    for day in 1..=days {
        let mut day_in = 0.0f32;
        let mut day_out = 0.0f32;
        for f in &cfg.flows {
            let curve_val = f
                .curve_id
                .as_ref()
                .and_then(|cid| curves.get(cid))
                .map(|c| c.evaluate(day as f32))
                .unwrap_or(1.0);
            let amt = (f.daily_base + f.daily_linear_growth * (day as f32 - 1.0)).max(0.0) * curve_val.max(0.0);
            if f.is_inflow {
                day_in += amt;
            } else {
                day_out += amt;
            }
        }
        gold += day_in - day_out;
        if gold < cfg.deflation_floor_gold {
            broke_days += 1;
        }
        gold = gold.max(0.0);
        peak = peak.max(gold);
        min_g = min_g.min(gold);
        total_in += day_in;
        total_out += day_out;
        series.push(EconomyDaySample {
            day,
            inflow: day_in,
            outflow: day_out,
            gold,
        });
    }

    let net_sink_ratio = if total_in > 1e-4 {
        total_out / total_in
    } else {
        0.0
    };
    let mut alerts = Vec::new();
    let base_ref = cfg.starting_gold.max(100.0);
    if peak > base_ref * cfg.inflation_peak_multiplier || net_sink_ratio < cfg.min_sink_ratio {
        alerts.push(format!(
            "INFLATION_ALERT (peak={peak:.0}g, sink_ratio={:.2})",
            net_sink_ratio
        ));
    }
    if broke_days > 0 {
        alerts.push(format!(
            "DEFLATION_BANKRUPTCY_ALERT (min_gold={min_g:.0}g, days_below_floor={broke_days})"
        ));
    }

    EconomySimReport {
        id: cfg.id.clone(),
        days,
        final_gold: gold,
        peak_gold: peak,
        min_gold: min_g,
        total_inflow: total_in,
        total_outflow: total_out,
        net_sink_ratio,
        daily_series: series,
        alerts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balance_curve_evaluates_samples_and_validates_all_formulas() {
        let pow = BalanceCurve2d {
            id: "xp".into(),
            name: "XP Curve".into(),
            x_min: 1.0,
            x_max: 20.0,
            formula: CurveFormula::Power {
                base: 50.0,
                coeff: 12.0,
                exponent: 1.4,
            },
            monotonic_non_decreasing: true,
        };
        assert!(pow.validate().is_empty());
        assert!(pow.evaluate(10.0) > pow.evaluate(5.0));
        assert_eq!(pow.sample_series(10).len(), 10);

        let pw = BalanceCurve2d {
            id: "tier".into(),
            name: "Tier Piecewise".into(),
            x_min: 0.0,
            x_max: 10.0,
            formula: CurveFormula::Piecewise {
                points: vec![[0.0, 10.0], [5.0, 20.0], [10.0, 40.0]],
            },
            monotonic_non_decreasing: true,
        };
        assert!(pw.validate().is_empty());
        assert!((pw.evaluate(2.5) - 15.0).abs() < 1e-4);

        let bad = BalanceCurve2d {
            id: "bad_mono".into(),
            name: "Falling".into(),
            x_min: 1.0,
            x_max: 10.0,
            formula: CurveFormula::Linear {
                base: 100.0,
                slope: -5.0,
            },
            monotonic_non_decreasing: true,
        };
        assert!(bad.validate().iter().any(|s| s.contains("monotonic_non_decreasing")));
    }

    #[test]
    fn balance_table_roundtrips_csv_json_and_catches_schema_violations() {
        let schema = BalanceTableSchema {
            primary_key: Some("id".into()),
            columns: vec![
                BalanceColumnSchema {
                    name: "id".into(),
                    field_type: BalanceFieldType::Str,
                    required: true,
                    min: None,
                    max: None,
                    allowed_values: Vec::new(),
                },
                BalanceColumnSchema {
                    name: "tier".into(),
                    field_type: BalanceFieldType::Int,
                    required: true,
                    min: Some(1.0),
                    max: Some(5.0),
                    allowed_values: Vec::new(),
                },
                BalanceColumnSchema {
                    name: "rarity".into(),
                    field_type: BalanceFieldType::Str,
                    required: true,
                    min: None,
                    max: None,
                    allowed_values: vec!["common".into(), "rare".into(), "epic".into()],
                },
                BalanceColumnSchema {
                    name: "sell_price".into(),
                    field_type: BalanceFieldType::Float,
                    required: true,
                    min: Some(1.0),
                    max: Some(9999.0),
                    allowed_values: Vec::new(),
                },
            ],
        };
        let csv_in = "id,tier,rarity,sell_price\nsword_1,2,rare,125.5\n\"shield,oak\",1,common,45.0\n";
        let tbl = BalanceTable2d::from_csv("items", csv_in).unwrap();
        assert!(tbl.validate(&schema).is_empty());
        assert_eq!(tbl.rows[1][0], "shield,oak");

        let json_recs = tbl.to_json_records(&schema);
        assert_eq!(json_recs[0]["tier"], serde_json::json!(2));
        let back = BalanceTable2d::from_json_records("items", &json_recs, tbl.headers.clone()).unwrap();
        assert_eq!(back.rows, tbl.rows);
        assert!(back.to_csv().contains("\"shield,oak\""));

        let bad_csv = "id,tier,rarity,sell_price\ndup,9,mythic,-5\ndup,2,rare,10\n";
        let bad_tbl = BalanceTable2d::from_csv("bad", bad_csv).unwrap();
        let issues = bad_tbl.validate(&schema);
        assert!(issues.iter().any(|s| s.contains("duplicate primary key")));
        assert!(issues.iter().any(|s| s.contains("out of range")));
        assert!(issues.iter().any(|s| s.contains("allowlist")));
    }

    #[test]
    fn monte_carlo_combat_sim_1000_trials_is_deterministic_and_alerts_imbalance() {
        let balanced = CombatSimConfig {
            id: "fair_duel".into(),
            player: CombatSimActor {
                name: "Hero".into(),
                stats: StatBlock2d {
                    max_hp: 150,
                    attack: 18,
                    defense: 5,
                    crit_rate: 0.25,
                    crit_mult: 1.7,
                    armor_pen: 0.15,
                    poise_max: 50.0,
                    element_res: 0.0,
                },
                base_damage: 14,
                attack_interval_sec: 0.85,
                posture_damage: 18.0,
            },
            enemy: CombatSimActor {
                name: "Stone Guardian".into(),
                stats: StatBlock2d {
                    max_hp: 210,
                    attack: 17,
                    defense: 5,
                    crit_rate: 0.22,
                    crit_mult: 1.75,
                    armor_pen: 0.15,
                    poise_max: 60.0,
                    element_res: 0.0,
                },
                base_damage: 16,
                attack_interval_sec: 0.90,
                posture_damage: 16.0,
            },
            trials: 1000,
            seed: 42,
            max_duration_sec: 60.0,
            target_win_rate_range: [0.40, 0.95],
            target_ttk_range: [3.0, 20.0],
        };
        let r1 = run_combat_monte_carlo(&balanced);
        let r2 = run_combat_monte_carlo(&balanced);
        assert_eq!(r1, r2);
        assert_eq!(r1.trials, 1000);
        assert!(r1.win_rate >= 0.50, "win_rate={}", r1.win_rate);
        assert!(r1.p95_ttk_sec >= r1.p50_ttk_sec);
        assert!(r1.alerts.is_empty(), "unexpected alerts: {:?}", r1.alerts);

        let mut overtuned = balanced.clone();
        overtuned.enemy.stats.max_hp = 2500;
        overtuned.enemy.stats.attack = 85;
        let r_bad = run_combat_monte_carlo(&overtuned);
        assert!(r_bad.alerts.iter().any(|a| a.contains("LOW_WIN_RATE_ALERT")));
    }

    #[test]
    fn economy_sim_30d_tracks_healthy_and_hyperinflation_alerts() {
        let mut curves = BTreeMap::new();
        curves.insert(
            "farm_yield".into(),
            BalanceCurve2d {
                id: "farm_yield".into(),
                name: "Farm Yield".into(),
                x_min: 1.0,
                x_max: 30.0,
                formula: CurveFormula::Linear {
                    base: 1.0,
                    slope: 0.03,
                },
                monotonic_non_decreasing: true,
            },
        );
        let healthy = EconomySimConfig {
            id: "windrest_30d".into(),
            days: 30,
            starting_gold: 500.0,
            flows: vec![
                EconomySourceSink {
                    id: "crops".into(),
                    label: "Crop Sales".into(),
                    is_inflow: true,
                    daily_base: 160.0,
                    daily_linear_growth: 4.0,
                    curve_id: Some("farm_yield".into()),
                },
                EconomySourceSink {
                    id: "upkeep".into(),
                    label: "Seeds & Gear Upkeep".into(),
                    is_inflow: false,
                    daily_base: 170.0,
                    daily_linear_growth: 4.5,
                    curve_id: None,
                },
            ],
            inflation_peak_multiplier: 10.0,
            deflation_floor_gold: 10.0,
            min_sink_ratio: 0.45,
        };
        let rep = run_economy_sim(&healthy, &curves);
        assert_eq!(rep.daily_series.len(), 30);
        assert!(rep.alerts.is_empty(), "unexpected alerts: {:?}", rep.alerts);

        let hyper = EconomySimConfig {
            id: "broken_faucet".into(),
            days: 30,
            starting_gold: 500.0,
            flows: vec![
                EconomySourceSink {
                    id: "faucet".into(),
                    label: "Runaway Drops".into(),
                    is_inflow: true,
                    daily_base: 900.0,
                    daily_linear_growth: 50.0,
                    curve_id: None,
                },
                EconomySourceSink {
                    id: "tiny_sink".into(),
                    label: "Repair".into(),
                    is_inflow: false,
                    daily_base: 20.0,
                    daily_linear_growth: 0.0,
                    curve_id: None,
                },
            ],
            inflation_peak_multiplier: 6.0,
            deflation_floor_gold: 0.0,
            min_sink_ratio: 0.30,
        };
        let rep_bad = run_economy_sim(&hyper, &curves);
        assert!(rep_bad.alerts.iter().any(|a| a.contains("INFLATION_ALERT")));
    }
}
