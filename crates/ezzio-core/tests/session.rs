use std::path::PathBuf;

use ezzio_core::error::CoreError;
use ezzio_core::session::parse_session;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/sessions")
        .join(name)
}

#[test]
fn ai_title_last_wins() {
    let s = parse_session(&fixture("ai-title-last-wins.jsonl")).unwrap();
    assert_eq!(s.title, "Second");
    assert!(s.title_is_ai);
}

#[test]
fn title_falls_back_to_first_prompt() {
    let s = parse_session(&fixture("title-fallback.jsonl")).unwrap();
    assert_eq!(
        s.title,
        "fix the login page please and also check the session timeou…"
    );
    assert_eq!(s.title.chars().count(), 60);
    assert!(!s.title_is_ai);
}

#[test]
fn two_orgs_in_order() {
    let s = parse_session(&fixture("two-orgs.jsonl")).unwrap();
    assert_eq!(s.org_ids, vec!["org-a".to_string(), "org-b".to_string()]);
}

#[test]
fn streamed_usage_counted_once() {
    let s = parse_session(&fixture("streamed-usage.jsonl")).unwrap();
    assert_eq!(s.usage.output, 55);
    assert_eq!(s.usage.input, 2);
}

#[test]
fn sidechain_usage_separate() {
    let s = parse_session(&fixture("sidechain-usage.jsonl")).unwrap();
    assert_eq!(s.usage.output, 4);
    assert_eq!(s.subagent_usage.output, 7);
}

#[test]
fn tool_results_not_prompts() {
    let s = parse_session(&fixture("tool-results.jsonl")).unwrap();
    assert_eq!(s.prompts, 2);
    assert_eq!(s.last_stop_reason.as_deref(), Some("end_turn"));
}

#[test]
fn partial_last_line_is_skipped() {
    let s = parse_session(&fixture("partial-last-line.jsonl")).unwrap();
    assert_eq!(s.prompts, 2);
    assert_eq!(s.id, "partial-last-line");
    assert_eq!(s.project_dir, "sessions");
    assert_eq!(s.cwd.as_deref(), Some("/home/dev/shop-app"));
    assert!(s.started_at.is_some());
    assert!(s.last_activity > s.started_at);
}

#[test]
fn no_messages_is_not_a_session() {
    let r = parse_session(&fixture("no-messages.jsonl"));
    assert!(matches!(r, Err(CoreError::NotASession)));
}

#[test]
fn multibyte_cut_last_line_is_skipped() {
    let s = parse_session(&fixture("multibyte-cut.jsonl")).unwrap();
    assert_eq!(s.prompts, 1);
    assert_eq!(s.title, "première question");
}

#[test]
fn waiting_after_tool_use() {
    assert!(parse_session(&fixture("waiting-tool.jsonl")).unwrap().waiting_on_claude);
}

#[test]
fn waiting_after_new_prompt() {
    assert!(parse_session(&fixture("waiting-prompt.jsonl")).unwrap().waiting_on_claude);
}

#[test]
fn not_waiting_after_end_turn() {
    assert!(!parse_session(&fixture("tool-results.jsonl")).unwrap().waiting_on_claude);
}

#[test]
fn sidechain_lines_do_not_change_waiting() {
    assert!(!parse_session(&fixture("waiting-sidechain.jsonl")).unwrap().waiting_on_claude);
}

mod status {
    use chrono::{Duration, TimeZone, Utc};
    use ezzio_core::session::{session_status, SessionStatus};

    #[test]
    fn status_running_when_recent_and_waiting() {
        let now = Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap();
        let last = Some(now - Duration::minutes(3));
        assert_eq!(session_status(true, last, now), SessionStatus::Running);
        assert_eq!(session_status(false, last, now), SessionStatus::Done);
    }

    #[test]
    fn status_done_when_stale() {
        let now = Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap();
        assert_eq!(session_status(true, Some(now - Duration::minutes(30)), now), SessionStatus::Done);
        assert_eq!(session_status(true, None, now), SessionStatus::Done);
    }
}

#[test]
fn title_skips_caveat_and_shows_command() {
    let s = parse_session(&fixture("caveat-first.jsonl")).unwrap();
    assert_eq!(s.title, "/model opus");
}

#[test]
fn interrupted_session_is_not_waiting() {
    let s = parse_session(&fixture("interrupted.jsonl")).unwrap();
    assert!(!s.waiting_on_claude);
    assert_eq!(s.prompts, 1);
}

#[test]
fn background_tasks_still_running() {
    let s = parse_session(&fixture("background.jsonl")).unwrap();
    let names: Vec<(&str, &str)> = s.background.iter().map(|b| (b.kind.as_str(), b.description.as_str())).collect();
    // The tests reported back; the dev server and the review agent did not.
    assert_eq!(names, vec![("command", "Start the dev server"), ("agent", "Review the cart code")]);
    assert!(s.background[0].started_at.is_some());
}

#[test]
fn foreground_tools_are_not_background_tasks() {
    let s = parse_session(&fixture("tool-results.jsonl")).unwrap();
    assert!(s.background.is_empty());
}

mod background_rule {
    use chrono::{Duration, TimeZone, Utc};
    use ezzio_core::session::background_visible;

    #[test]
    fn shown_while_recent_or_in_a_live_tab() {
        let now = Utc.with_ymd_and_hms(2026, 12, 1, 22, 0, 0).unwrap();
        assert!(background_visible(Some(now - Duration::hours(2)), now, false, false));
        assert!(!background_visible(Some(now - Duration::hours(13)), now, false, false), "quiet 12 h: assume Claude is gone");
        assert!(background_visible(Some(now - Duration::hours(30)), now, true, false), "its Ezzio tab still runs");
        assert!(!background_visible(Some(now - Duration::minutes(5)), now, false, true), "its Ezzio tab exited");
        assert!(!background_visible(None, now, false, false));
    }
}

#[test]
fn stopped_or_id_only_notified_tasks_are_finished() {
    // TaskStop names the background id (b4); a notice can carry only <task-id> (b5).
    let s = parse_session(&fixture("background.jsonl")).unwrap();
    let names: Vec<&str> = s.background.iter().map(|b| b.description.as_str()).collect();
    assert_eq!(names, vec!["Start the dev server", "Review the cart code"]);
}

#[test]
fn current_skill_is_last_skill_of_this_turn() {
    let s = parse_session(&fixture("skills-midturn.jsonl")).unwrap();
    assert_eq!(s.current_skill.as_ref().map(|(n, _)| n.as_str()), Some("writing-plans"));
}

#[test]
fn new_prompt_clears_current_skill() {
    assert!(parse_session(&fixture("skills-later.jsonl")).unwrap().current_skill.is_none());
}

#[test]
fn skills_used_distinct_in_order() {
    let s = parse_session(&fixture("skills-later.jsonl")).unwrap();
    assert_eq!(s.skills_used, vec!["brainstorming", "writing-plans"]);
}
