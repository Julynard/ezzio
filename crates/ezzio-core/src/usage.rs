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
CREATE INDEX IF NOT EXISTS usage_by_session ON usage_samples(session_id, at);
";

/// The slope of the last hour of the 5-hour window gives "time left at this pace".
const PACE_MINUTES: i64 = 60;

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
    /// Minutes until the 5-hour limit at the recent pace, capped by the reset.
    pub minutes_left: Option<u32>,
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
    at: DateTime<Utc>,
    five: Option<Window>,
    week: Option<Window>,
}

fn rows(stmt: &mut rusqlite::Statement, p: &[&dyn rusqlite::ToSql]) -> Result<Vec<Row>, CoreError> {
    let out = stmt.query_map(p, |r| {
        let w = |pc: Option<u8>, reset: Option<String>| pc.map(|pct| Window { pct, resets_at: parse(reset) });
        Ok(Row {
            at: parse(r.get(0)?).unwrap_or_default(),
            five: w(r.get(1)?, r.get(2)?),
            week: w(r.get(3)?, r.get(4)?),
        })
    })?;
    Ok(out.collect::<Result<_, _>>()?)
}

/// Points of the 5-hour window used across samples of one window (the one of
/// the latest sample).
fn share_of(samples: &[Row]) -> Option<u8> {
    let current = samples.iter().filter_map(|r| r.five.as_ref()).last()?.resets_at;
    let pcts: Vec<u8> = samples.iter().filter_map(|r| r.five.as_ref()).filter(|w| w.resets_at == current).map(|w| w.pct).collect();
    Some(pcts.iter().max()? - pcts.iter().min()?)
}

impl Index {
    /// Stores a status line sample for an account, unless nothing changed
    /// since that session's previous sample.
    pub fn record_sample(&self, org: &str, s: &Snapshot) -> Result<(), CoreError> {
        let key = |w: &Option<Window>| w.as_ref().map(|w| (w.pct, ts(&w.resets_at)));
        let prev: Option<(Option<u8>, Option<u8>, Option<String>, Option<u8>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT context_pct, five_pct, five_reset, week_pct, week_reset FROM usage_samples
                 WHERE session_id = ?1 ORDER BY at DESC LIMIT 1",
                params![s.session_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        if let Some((ctx, fp, fr, wp, wr)) = prev {
            let same = ctx == s.context_pct
                && key(&s.five_hour) == fp.map(|p| (p, fr.clone()))
                && key(&s.seven_day) == wp.map(|p| (p, wr.clone()));
            if same {
                return Ok(());
            }
        }
        self.conn.execute(
            "INSERT INTO usage_samples (org, session_id, cwd, model, at, context_pct, five_pct, five_reset, week_pct, week_reset)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                org,
                s.session_id,
                s.cwd,
                s.model,
                ts(&Some(s.at)),
                s.context_pct,
                s.five_hour.as_ref().map(|w| w.pct),
                s.five_hour.as_ref().and_then(|w| ts(&w.resets_at)),
                s.seven_day.as_ref().map(|w| w.pct),
                s.seven_day.as_ref().and_then(|w| ts(&w.resets_at)),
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
            let mut stmt = self.conn.prepare(
                "SELECT at, five_pct, five_reset, week_pct, week_reset FROM usage_samples WHERE org = ?1 ORDER BY at",
            )?;
            let all = rows(&mut stmt, &[&org])?;
            let Some(last) = all.last() else { continue };
            let minutes_left = last.five.as_ref().and_then(|w| {
                let since = last.at - chrono::Duration::minutes(PACE_MINUTES);
                let first = all.iter().filter(|r| r.at >= since).filter_map(|r| r.five.as_ref().map(|f| (r.at, f))).find(|(_, f)| f.resets_at == w.resets_at)?;
                let mins = (last.at - first.0).num_seconds() as f64 / 60.0;
                let rise = w.pct as f64 - first.1.pct as f64;
                if mins <= 0.0 || rise <= 0.0 {
                    return None;
                }
                let mut left = (100.0 - w.pct as f64) / (rise / mins);
                if let Some(reset) = w.resets_at {
                    left = left.min(((reset - now).num_seconds() as f64 / 60.0).max(0.0));
                }
                Some(left.round() as u32)
            });
            out.push(AccountUsage { org, five_hour: last.five.clone(), seven_day: last.week.clone(), as_of: last.at, minutes_left });
        }
        Ok(out)
    }

    /// 5-hour points this session used (current window only), if known.
    pub fn session_share(&self, session_id: &str) -> Result<Option<u8>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT at, five_pct, five_reset, week_pct, week_reset FROM usage_samples WHERE session_id = ?1 ORDER BY at",
        )?;
        Ok(share_of(&rows(&mut stmt, &[&session_id])?))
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
                 FROM usage_samples WHERE session_id = ?1 ORDER BY at DESC LIMIT 1",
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

    /// Weekly-limit points gained since `since` (for "used today"): the
    /// latest value minus the last value before `since` (or the first after).
    pub fn week_gain_since(&self, org: &str, since: DateTime<Utc>) -> Result<Option<u8>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT at, five_pct, five_reset, week_pct, week_reset FROM usage_samples WHERE org = ?1 ORDER BY at",
        )?;
        let all = rows(&mut stmt, &[&org])?;
        let weeks: Vec<(DateTime<Utc>, u8)> = all.iter().filter_map(|r| r.week.as_ref().map(|w| (r.at, w.pct))).collect();
        let Some(&(_, last)) = weeks.last() else { return Ok(None) };
        let base = weeks.iter().rev().find(|(t, _)| *t < since).or_else(|| weeks.iter().find(|(t, _)| *t >= since));
        Ok(base.map(|&(_, b)| last.saturating_sub(b)))
    }
}
