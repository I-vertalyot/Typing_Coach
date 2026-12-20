//! Two Macs syncing through one shared folder (a temporary folder stands in for iCloud Drive).

use std::fs;
use std::path::PathBuf;
use typing_core::files::*;
use typing_core::state::*;

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("tt-sync-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn with_hist(id: &str, t: f64) -> State {
    let mut s = State::default();
    s.history.push(Hist { id: id.into(), t, ..Default::default() });
    s
}

#[test]
fn two_macs_share_progress_without_conflicts() {
    let dir = tmp("two");
    // Mac A practices and writes its file
    let mut a = with_hist("a1", 1.0);
    a.daily_by_dev.insert("macA".into(), [("2026-12-20".to_string(), 60.0)].into());
    write_atomic(&own_file(&dir, "macA"), &serde_json::to_string(&a).unwrap()).unwrap();
    // Mac B practices at the same time
    let mut b = with_hist("b1", 2.0);
    b.daily_by_dev.insert("macB".into(), [("2026-12-20".to_string(), 120.0)].into());
    b.texts.insert("t1".into(), Text { id: "t1".into(), title: "From B".into(), body: "x".into(), updated_at: 5.0, ..Default::default() });
    write_atomic(&own_file(&dir, "macB"), &serde_json::to_string(&b).unwrap()).unwrap();

    // A reads the folder: it gets B's exercise, practice time and text; its own stay
    let r = merge_folder(&dir, "macA", &a);
    assert!(r.changed_local && r.changed_own);
    assert_eq!(r.devices, 1);
    assert_eq!(r.state.history.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), vec!["a1", "b1"]);
    assert_eq!(sum_nums(&r.state.daily_by_dev)["2026-12-20"], 180.0, "time from both Macs adds up");
    assert_eq!(r.state.texts["t1"].title, "From B");
    write_atomic(&own_file(&dir, "macA"), &serde_json::to_string(&r.state).unwrap()).unwrap();

    // B reads: same result; reading again changes nothing
    let rb = merge_folder(&dir, "macB", &b);
    assert_eq!(rb.state.history.len(), 2);
    assert_eq!(sum_nums(&rb.state.daily_by_dev)["2026-12-20"], 180.0);
    let again = merge_folder(&dir, "macA", &r.state);
    assert!(!again.changed_local && !again.changed_own, "nothing new: no write, no update");

    // B deletes the text; A gets the deletion
    let mut b2 = rb.state.clone();
    b2.texts.remove("t1");
    b2.texts_deleted.insert("t1".into(), 9.0);
    write_atomic(&own_file(&dir, "macB"), &serde_json::to_string(&b2).unwrap()).unwrap();
    let r2 = merge_folder(&dir, "macA", &r.state);
    assert!(r2.changed_local);
    assert!(!r2.state.texts.contains_key("t1"));
    // only the two files and no temporary files remain
    let names: Vec<String> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn icloud_placeholders_and_broken_files() {
    let dir = tmp("ph");
    fs::write(dir.join(".progress-macC.json.icloud"), "x").unwrap();
    fs::write(dir.join("progress-macD.json"), "{ not json").unwrap();
    fs::write(dir.join("notes.txt"), "hello").unwrap();
    assert_eq!(placeholders(&dir), vec![dir.join("progress-macC.json")]);
    let r = merge_folder(&dir, "macA", &with_hist("a1", 1.0));
    assert_eq!(r.state.history.len(), 1, "a broken file is skipped");
    assert_eq!(r.devices, 1);
    let _ = fs::remove_dir_all(&dir);
}
