//! Plan usage from status lines (§5.8): each session's latest status line
//! (saved by Ezzio's wrapper) becomes a sample; bars, pace and shares are
//! derived from the samples. Percentages only.

use std::fs;
use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::Value;

use crate::error::CoreError;
use crate::index::Index;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS usage_samples (
    org TEXT NOT NULL,
    session_id TEXT NOT NULL,
    cwd TEXT,
    model TEXT,
    at TEXT NOT NULL,
    context_pct INTEGER,
    five_pct INTEGER,
    five_reset TEXT,
    week_pct INTEGER,
    week_reset TEXT
);
CREATE INDEX IF NOT EXISTS usage_by_org ON usage_samples(org, at);
CREATE INDEX IF NOT EXISTS usage_by_window ON usage_samples(org, five_reset, at);
CREATE TABLE IF NOT EXISTS session_status (
    session_id TEXT PRIMARY KEY,
    org TEXT NOT NULL,
    cwd TEXT,
    model TEXT,
    at TEXT NOT NULL,
    context_pct INTEGER,
    five_pct INTEGER,
    five_reset TEXT,
    week_pct INTEGER,
    week_reset TEXT
);
CREATE INDEX IF NOT EXISTS usage_by_session ON usage_samples(session_id, at);
";

/// The slope of the last hour of the 5-hour window gives "time left at this
/// pace", once it spans at least PACE_MIN_MINUTES and PACE_MIN_RISE points
/// (whole-number percentages make short spans meaningless).
const PACE_MINUTES: i64 = 60;
const PACE_MIN_MINUTES: f64 = 10.0;
const PACE_MIN_RISE: f64 = 2.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Window {
    pub pct: u8,
    pub resets_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snapshot {
    pub session_id: String,
    pub cwd: Option<String>,
    pub model: Option<String>,
    pub context_pct: Option<u8>,
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    /// When the status line was written (the file's modified time).
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AccountUsage {
    pub org: String,
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    pub as_of: DateTime<Utc>,
    /// Minutes until the 5-hour limit at the recent pace, when that comes
    /// before the window resets.
    pub minutes_left: Option<u32>,
    /// At the recent pace the window resets before the limit is reached.
    pub resets_first: bool,
}

fn pct(v: Option<&Value>) -> Option<u8> {
    v.and_then(Value::as_f64).map(|p| p.clamp(0.0, 100.0).round() as u8)
}

fn window(v: Option<&Value>) -> Option<Window> {
    let v = v?;
    Some(Window {
        pct: pct(v.get("used_percentage"))?,
        resets_at: v.get("resets_at").and_then(Value::as_i64).and_then(|s| DateTime::from_timestamp(s, 0)),
    })
}

/// None for a file that can't be read or parsed (for example half-written).
pub fn read_snapshot(path: &Path, at: DateTime<Utc>) -> Option<Snapshot> {
    let v: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let text = |p: &str| v.pointer(p).and_then(Value::as_str).map(str::to_string);
    Some(Snapshot {
        session_id: text("/session_id")?,
        cwd: text("/workspace/current_dir"),
        model: text("/model/display_name").or_else(|| text("/model/id")),
        context_pct: pct(v.pointer("/context_window/used_percentage")),
        five_hour: window(v.pointer("/rate_limits/five_hour")),
        seven_day: window(v.pointer("/rate_limits/seven_day")),
        at,
    })
}

fn ts(t: &Option<DateTime<Utc>>) -> Option<String> {
    t.map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

fn parse(s: Option<String>) -> Option<DateTime<Utc>> {
    s.and_then(|s| DateTime::parse_from_rfc3339(&s).ok()).map(|t| t.with_timezone(&Utc))
}

struct Row {
    session_id: String,
    at: DateTime<Utc>,
    five: Option<Window>,
    week: Option<Window>,
}

const COLS: &str = "session_id, at, five_pct, five_reset, week_pct, week_reset";

fn rows(stmt: &mut rusqlite::Statement, p: &[&dyn rusqlite::ToSql]) -> Result<Vec<Row>, CoreError> {
    let out = stmt.query_map(p, |r| {
        let w = |pc: Option<u8>, reset: Option<String>| pc.map(|pct| Window { pct, resets_at: parse(reset) });
        Ok(Row {
            session_id: r.get(0)?,
            at: parse(r.get(1)?).unwrap_or_default(),
            five: w(r.get(2)?, r.get(3)?),
            week: w(r.get(4)?, r.get(5)?),
        })
    })?;
    Ok(out.collect::<Result<_, _>>()?)
}

/// None once the window has reset: the old number is over, and what was used
/// since then (elsewhere, or in a folder Ezzio isn't connected to) isn't known.
fn current(w: Option<Window>, now: DateTime<Utc>) -> Option<Window> {
    w.filter(|w| w.resets_at.is_none_or(|r| r > now))
}

impl Index {
    /// Stores a status line: its model and context always (for the status
    /// bar), and a usage sample only when the limits moved.
    pub fn record_sample(&self, org: &str, s: &Snapshot) -> Result<(), CoreError> {
        let five = s.five_hour.as_ref();
        let week = s.seven_day.as_ref();
        self.conn.execute(
            "INSERT INTO session_status (session_id, org, cwd, model, at, context_pct, five_pct, five_reset, week_pct, week_reset)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(session_id) DO UPDATE SET org = excluded.org, cwd = excluded.cwd, model = excluded.model,
                at = excluded.at, context_pct = excluded.context_pct, five_pct = excluded.five_pct,
                five_reset = excluded.five_reset, week_pct = excluded.week_pct, week_reset = excluded.week_reset",
            params![
                s.session_id, org, s.cwd, s.model, ts(&Some(s.at)), s.context_pct,
                five.map(|w| w.pct), five.and_then(|w| ts(&w.resets_at)),
                week.map(|w| w.pct), week.and_then(|w| ts(&w.resets_at)),
            ],
        )?;
        if five.is_none() && week.is_none() {
            return Ok(());
        }
        let key = |w: Option<&Window>| w.map(|w| (w.pct, ts(&w.resets_at)));
        let prev: Option<(Option<u8>, Option<String>, Option<u8>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT five_pct, five_reset, week_pct, week_reset FROM usage_samples
                 WHERE session_id = ?1 ORDER BY at DESC LIMIT 1",
                params![s.session_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        if let Some((fp, fr, wp, wr)) = prev {
            if key(five) == fp.map(|p| (p, fr)) && key(week) == wp.map(|p| (p, wr)) {
                return Ok(());
            }
        }
        self.conn.execute(
            "INSERT INTO usage_samples (org, session_id, cwd, model, at, context_pct, five_pct, five_reset, week_pct, week_reset)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                org, s.session_id, s.cwd, s.model, ts(&Some(s.at)), s.context_pct,
                five.map(|w| w.pct), five.and_then(|w| ts(&w.resets_at)),
                week.map(|w| w.pct), week.and_then(|w| ts(&w.resets_at)),
            ],
        )?;
        Ok(())
    }

    /// Latest usage per account, with time left at the recent pace.
    pub fn account_usage(&self, now: DateTime<Utc>) -> Result<Vec<AccountUsage>, CoreError> {
        let mut orgs_stmt = self.conn.prepare("SELECT DISTINCT org FROM usage_samples ORDER BY org")?;
        let orgs: Vec<String> = orgs_stmt.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut out = Vec::new();
        for org in orgs {
            let mut last_stmt = self.conn.prepare(&format!("SELECT {COLS} FROM usage_samples WHERE org = ?1 ORDER BY at DESC LIMIT 1"))?;
            let Some(last) = rows(&mut last_stmt, &[&org])?.pop() else { continue };
            let since = ts(&Some(last.at - chrono::Duration::minutes(PACE_MINUTES)));
            let mut recent_stmt = self.conn.prepare(&format!("SELECT {COLS} FROM usage_samples WHERE org = ?1 AND at >= ?2 ORDER BY at"))?;
            let recent = rows(&mut recent_stmt, &[&org, &since])?;

            let mut minutes_left = None;
            let mut resets_first = false;
            let fresh = now - last.at <= chrono::Duration::minutes(PACE_MINUTES);
            if let Some(w) = last.five.as_ref().filter(|w| fresh && w.resets_at.is_none_or(|r| r > now)) {
                let first = recent.iter().filter_map(|r| r.five.as_ref().map(|f| (r.at, f))).find(|(_, f)| f.resets_at == w.resets_at);
                if let Some((t, f)) = first {
                    let mins = (last.at - t).num_seconds() as f64 / 60.0;
                    let rise = w.pct as f64 - f.pct as f64;
                    if mins >= PACE_MIN_MINUTES && rise >= PACE_MIN_RISE {
                        let to_limit = (100.0 - w.pct as f64) / (rise / mins) - (now - last.at).num_seconds() as f64 / 60.0;
                        let to_reset = w.resets_at.map(|r| (r - now).num_seconds() as f64 / 60.0);
                        if to_reset.is_some_and(|r| r < to_limit) {
                            resets_first = true;
                        } else {
                            minutes_left = Some(to_limit.max(0.0).round() as u32);
                        }
                    }
                }
            }
            out.push(AccountUsage {
                org,
                five_hour: current(last.five.clone(), now),
                seven_day: current(last.week.clone(), now),
                as_of: last.at,
                minutes_left,
                resets_first,
            });
        }
        Ok(out)
    }

    /// 5-hour points this session used in its latest window: the account's
    /// samples in time order, each rise credited to the session that showed it
    /// (parallel sessions don't count each other's work). None with fewer than
    /// two samples.
    pub fn session_share(&self, session_id: &str) -> Result<Option<u8>, CoreError> {
        let latest: Option<(String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT org, five_reset FROM usage_samples WHERE session_id = ?1 AND five_pct IS NOT NULL ORDER BY at DESC LIMIT 1",
                params![session_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((org, reset)) = latest else { return Ok(None) };
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COLS} FROM usage_samples WHERE org = ?1 AND five_reset IS ?2 AND five_pct IS NOT NULL ORDER BY at"
        ))?;
        let window = rows(&mut stmt, &[&org, &reset])?;
        if window.iter().filter(|r| r.session_id == session_id).count() < 2 {
            return Ok(None);
        }
        let mut prev: Option<u8> = None;
        let mut mine: u32 = 0;
        for r in &window {
            let p = r.five.as_ref().map(|w| w.pct).unwrap_or(0);
            if let Some(before) = prev {
                if r.session_id == session_id && p > before {
                    mine += (p - before) as u32;
                }
            }
            prev = Some(p);
        }
        Ok(Some(mine.min(100) as u8))
    }

    /// "Sessions here usually use A–B%": the middle half of past session
    /// shares in this folder, once there are at least 3.
    pub fn project_range(&self, cwd: &str) -> Result<Option<(u8, u8)>, CoreError> {
        let mut stmt = self.conn.prepare("SELECT DISTINCT session_id FROM usage_samples WHERE cwd = ?1")?;
        let ids: Vec<String> = stmt.query_map(params![cwd], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut shares: Vec<u8> = Vec::new();
        for id in ids {
            if let Some(s) = self.session_share(&id)? {
                shares.push(s);
            }
        }
        if shares.len() < 3 {
            return Ok(None);
        }
        shares.sort();
        let at = |q: f64| shares[((shares.len() - 1) as f64 * q).round() as usize];
        Ok(Some((at(0.25), at(0.75))))
    }

    /// The newest status line values of one session (for its status bar).
    pub fn latest_snapshot(&self, session_id: &str) -> Result<Option<Snapshot>, CoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT session_id, cwd, model, at, context_pct, five_pct, five_reset, week_pct, week_reset
                 FROM session_status WHERE session_id = ?1",
                params![session_id],
                |r| {
                    let w = |pc: Option<u8>, reset: Option<String>| pc.map(|pct| Window { pct, resets_at: parse(reset) });
                    Ok(Snapshot {
                        session_id: r.get(0)?,
                        cwd: r.get(1)?,
                        model: r.get(2)?,
                        at: parse(r.get(3)?).unwrap_or_default(),
                        context_pct: r.get(4)?,
                        five_hour: w(r.get(5)?, r.get(6)?),
                        seven_day: w(r.get(7)?, r.get(8)?),
                    })
                },
            )
            .optional()?)
    }

    /// Weekly-limit points gained since `since` (for "used today"): the latest
    /// value minus the last value before `since`; 0 as the base when the week
    /// reset in between.
    pub fn week_gain_since(&self, org: &str, since: DateTime<Utc>) -> Result<Option<u8>, CoreError> {
        let mut last_stmt = self.conn.prepare(&format!(
            "SELECT {COLS} FROM usage_samples WHERE org = ?1 AND week_pct IS NOT NULL ORDER BY at DESC LIMIT 1"
        ))?;
        let Some(last) = rows(&mut last_stmt, &[&org])?.pop() else { return Ok(None) };
        let Some(lw) = last.week else { return Ok(None) };
        let since_text = ts(&Some(since));
        let mut base_stmt = self.conn.prepare(&format!(
            "SELECT {COLS} FROM usage_samples WHERE org = ?1 AND week_pct IS NOT NULL AND at < ?2 ORDER BY at DESC LIMIT 1"
        ))?;
        let base = match rows(&mut base_stmt, &[&org, &since_text])?.pop().and_then(|r| r.week) {
            Some(b) if b.resets_at == lw.resets_at => b.pct,
            Some(_) => 0,
            None => {
                let mut first_stmt = self.conn.prepare(&format!(
                    "SELECT {COLS} FROM usage_samples WHERE org = ?1 AND week_pct IS NOT NULL AND at >= ?2 ORDER BY at LIMIT 1"
                ))?;
                rows(&mut first_stmt, &[&org, &since_text])?.pop().and_then(|r| r.week).map_or(lw.pct, |w| w.pct)
            }
        };
        Ok(Some(lw.pct.saturating_sub(base)))
    }
}
