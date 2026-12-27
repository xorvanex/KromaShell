use std::{error::Error, fs};

use super::*;

type Test = Result<(), Box<dyn Error>>;

const NOW: i64 = 1_000_000;

const FULL: &str = r#"{"model":{"id":"x"},"rate_limits":{
    "five_hour":{"used_percentage":41.6,"resets_at":1008400},
    "seven_day":{"used_percentage":18,"resets_at":1259200}}}"#;

fn temp_file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "kromashell-quota-{}-{name}.json",
        std::process::id()
    ))
}

fn temp_folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("kromashell-quota-{}-{name}", std::process::id()))
}

fn names(folder: &Path) -> io::Result<Vec<String>> {
    fs::read_dir(folder)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect()
}

fn window(used: u8, resets_at: i64) -> Option<Window> {
    Some(Window { used, resets_at })
}

fn week(used_percentage: &str, resets_at: &str) -> Option<Window> {
    let json = format!(
        r#"{{"rate_limits":{{"seven_day":{{"used_percentage":{used_percentage},"resets_at":{resets_at}}}}}}}"#
    );
    from_status_line(json.as_bytes(), NOW)?.seven_day
}

struct Broken;

impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("broken"))
    }
}

impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("broken"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_full_status_line_gives_both_windows() -> Test {
    let quota = from_status_line(FULL.as_bytes(), NOW).ok_or("no quota")?;
    assert_eq!(quota.saved_at, NOW);
    assert_eq!(quota.five_hour, window(42, 1_008_400));
    assert_eq!(quota.seven_day, window(18, 1_259_200));
    Ok(())
}

#[test]
fn a_plan_without_the_five_hour_window_gives_only_the_week() -> Test {
    let json = r#"{"rate_limits":{"seven_day":{"used_percentage":7,"resets_at":1259200}}}"#;
    let quota = from_status_line(json.as_bytes(), NOW).ok_or("no quota")?;
    assert_eq!(quota.five_hour, None);
    assert_eq!(quota.seven_day, window(7, 1_259_200));
    Ok(())
}

#[test]
fn a_bad_window_is_dropped_and_the_other_is_kept() -> Test {
    for five_hour in [
        "null",
        r#""5h""#,
        r#"{"used_percentage":"42","resets_at":1008400}"#,
        r#"{"used_percentage":null,"resets_at":1008400}"#,
        r#"{"used_percentage":42}"#,
        r#"{"resets_at":1008400}"#,
    ] {
        let json = format!(
            r#"{{"rate_limits":{{"five_hour":{five_hour},"seven_day":{{"used_percentage":18,"resets_at":1259200}}}}}}"#
        );
        let quota = from_status_line(json.as_bytes(), NOW).ok_or(five_hour)?;
        assert_eq!(quota.five_hour, None, "{five_hour}");
        assert_eq!(quota.seven_day, window(18, 1_259_200), "{five_hour}");
    }
    Ok(())
}

#[test]
fn rate_limits_without_a_usable_window_give_nothing() {
    for limits in [
        "{}",
        r#"{"five_hour":null,"seven_day":null}"#,
        r#"{"seven_day":{"used_percentage":"42","resets_at":1259200}}"#,
        r#""limits""#,
    ] {
        let json = format!(r#"{{"rate_limits":{limits}}}"#);
        assert_eq!(from_status_line(json.as_bytes(), NOW), None, "{limits}");
    }
}

#[test]
fn broken_json_gives_nothing() {
    assert_eq!(from_status_line(b"{\"rate_limits\": {", NOW), None);
    assert_eq!(from_status_line(b"", NOW), None);
    assert_eq!(from_status_line(&[0xff, 0xfe, 0x00], NOW), None);
}

#[test]
fn percentages_round_and_clamp() -> Test {
    let json = r#"{"rate_limits":{
        "five_hour":{"used_percentage":104.7,"resets_at":1008400},
        "seven_day":{"used_percentage":-1,"resets_at":1259200}}}"#;
    let quota = from_status_line(json.as_bytes(), NOW).ok_or("no quota")?;
    assert_eq!(quota.five_hour.map(|w| w.used), Some(100));
    assert_eq!(quota.seven_day.map(|w| w.used), Some(0));
    assert_eq!(week("0.5", "1259200").map(|w| w.used), Some(1));
    assert_eq!(week("99.5", "1259200").map(|w| w.used), Some(100));
    Ok(())
}

#[test]
fn reset_times_drop_their_fraction_and_saturate() {
    assert_eq!(week("1", "1008400.9"), window(1, 1_008_400));
    assert_eq!(week("1", "1e30"), window(1, i64::MAX));
    let negative = Quota {
        seven_day: week("1", "-5"),
        ..Quota::default()
    };
    assert!(negative.seven_day.is_some());
    assert_eq!(negative.windows(NOW), Vec::new());
}

#[test]
fn expired_windows_are_hidden_and_stale_snapshots_clear_bar_rows() {
    let quota = Quota {
        saved_at: NOW - 100,
        five_hour: window(90, NOW - 1),
        seven_day: window(10, NOW + 60),
    };
    assert_eq!(quota.summary(NOW), "7d 10%");
    assert_eq!(quota.bar_rows(NOW), vec![("7d", "10%".to_string(), 0.10)]);
    let stale = Quota {
        saved_at: NOW - 3601,
        five_hour: window(42, NOW + 10),
        seven_day: window(18, NOW + 20),
    };
    assert_eq!(stale.bar_rows(NOW), Vec::new());
    assert_eq!(stale.rows(NOW), Vec::new());
}

#[test]
fn durations_read_short() {
    assert_eq!(short_duration(0), "<1m");
    assert_eq!(short_duration(-5), "<1m");
    assert_eq!(short_duration(60), "1m");
    assert_eq!(short_duration(3600), "1h 0m");
    assert_eq!(short_duration(2 * 3600 + 14 * 60 + 30), "2h 14m");
    assert_eq!(short_duration(3 * 86400 + 4 * 3600 + 59 * 60), "3d 4h");
}

#[test]
fn a_saved_quota_loads_back_and_leaves_no_temp_file() -> Test {
    let folder = temp_folder("nested");
    let path = folder.join("KromaShell").join("claude-quota.json");
    let quota = Quota {
        saved_at: NOW,
        five_hour: window(42, NOW + 10),
        seven_day: Some(Window {
            used: 18,
            resets_at: NOW + 20,
        }),
    };
    save(&path, &quota)?;
    let loaded = load(&path)?;
    let list = names(&folder.join("KromaShell"))?;
    fs::remove_dir_all(&folder)?;
    assert_eq!(loaded, Some(quota));
    assert_eq!(list, ["claude-quota.json"]);
    Ok(())
}

#[test]
fn a_missing_file_loads_as_nothing_and_a_file_over_64_kib_is_capped() -> Test {
    assert_eq!(load(&temp_file("missing"))?, None);
    let path = temp_file("huge");
    fs::write(&path, " ".repeat(64 * 1024) + r#"{"savedAt":1}"#)?;
    let loaded = load(&path);
    fs::remove_file(&path)?;
    assert!(loaded.is_err());
    Ok(())
}

#[test]
fn capture_handles_tee_summary_bad_windows_and_limits() -> Test {
    let path = temp_file("tee");
    let mut output = Vec::new();
    capture(FULL.as_bytes(), &mut output, true, &path, NOW)?;
    assert_eq!(output, FULL.as_bytes());
    let mut summary = Vec::new();
    capture(FULL.as_bytes(), &mut summary, false, &path, NOW)?;
    assert_eq!(String::from_utf8(summary)?, "5h 42% | 7d 18%\n");
    let old = load(&path)?;
    let mut bad_out = Vec::new();
    let res = capture(
        br#"{"rate_limits":"bad"}"#[..].chain(std::io::empty()),
        &mut bad_out,
        true,
        &path,
        NOW,
    );
    assert_eq!(res.map_err(|e| e.kind()), Err(io::ErrorKind::InvalidData));
    assert_eq!(load(&path)?, old);
    let mut broken_out = Broken;
    assert!(capture(FULL.as_bytes(), &mut broken_out, true, &path, NOW).is_err());
    fs::remove_file(&path)?;
    Ok(())
}

#[test]
fn status_command_and_default_path_use_kromashell_identity() {
    assert_eq!(
        status_command(Path::new(r"C:\Tools\kromashell.exe")),
        "C:/Tools/kromashell.exe --claude-status"
    );
    assert_eq!(
        status_command(Path::new(r"C:\Program Files\KromaShell\kromashell.exe")),
        r#""C:/Program Files/KromaShell/kromashell.exe" --claude-status"#
    );
    assert_eq!(
        status_command(Path::new(r"C:\Users\a$b\it's\kromashell.exe")),
        r"'C:/Users/a$b/it'\''s/kromashell.exe' --claude-status"
    );
    assert!(default_path().ends_with(Path::new("KromaShell").join("claude-quota.json")));
}
