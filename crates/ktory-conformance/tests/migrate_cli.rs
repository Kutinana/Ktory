use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Fixtures(PathBuf);

impl Fixtures {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = env::temp_dir().join(format!(
            "migrate-ktory-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn script(&self, name: &str, text: &str) -> PathBuf {
        let file = self.0.join(name);
        fs::write(&file, text).unwrap();
        file
    }
}

impl Drop for Fixtures {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn migrate(flag: &str, paths: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_migrate-ktory"))
        .arg(flag)
        .args(paths)
        .output()
        .unwrap()
}

#[test]
fn write_keeps_migratable_edits_and_reports_errors_in_each_result() {
    let fixtures = Fixtures::new();
    let unknown = fixtures.script("inline error.ktr", ": <.wiat(1)>\n: **later**\n");
    let fence = fixtures.script(
        "fence.ktr",
        "\u{feff}? {true} : **before**\r\n: '''open\r\n: **maybe literal**\r\n",
    );
    let paths = [unknown.as_path(), fence.as_path()];
    let check = migrate("--check", &paths);
    assert_eq!(check.status.code(), Some(1));
    let stderr = String::from_utf8(check.stderr).unwrap();
    assert!(
        stderr.contains(&format!("{}:2:3 KTR_E014", unknown.display())),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!("{}:1:1 KTR_E015", fence.display())),
        "{stderr}"
    );
    assert_eq!(
        fs::read_to_string(&unknown).unwrap(),
        ": <.wiat(1)>\n: **later**\n"
    );

    let write = migrate("--write", &paths);
    assert_eq!(write.status.code(), Some(1));
    let stderr = std::str::from_utf8(&write.stderr).unwrap();
    assert!(
        stderr.contains(&format!("{}:1:3 KTR_E013", unknown.display())),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!("{}:3:3 KTR_E012", fence.display())),
        "{stderr}"
    );
    assert_eq!(
        fs::read_to_string(&unknown).unwrap(),
        ": <.wiat(1)>\n: <.b>later</.b>\n"
    );
    assert_eq!(
        fs::read_to_string(&fence).unwrap(),
        "\u{feff}#if true\r\n  : <.b>before</.b>\r\n: '''open\r\n: **maybe literal**\r\n"
    );

    let check = migrate("--check", &paths);
    assert_eq!(check.status.code(), Some(1));
    assert_eq!(check.stderr, write.stderr);
}

#[test]
fn write_keeps_menu_tags_at_menu_level_and_warns_with_the_original_line() {
    let fixtures = Fixtures::new();
    let loop_menu = fixtures.script("loop.ktr", "? {x} #choice\n  * [A]\n  .loop\n");
    let multiple_tags = fixtures.script(
        "tags.ktr",
        concat!(
            ": intro\n",
            "? {x} #choice .onMenu\n",
            "  * [A]\n",
            "    .onA\n",
            "  .between\n",
            "  * [B]\n",
            "  .after\n",
        ),
    );
    let paths = [loop_menu.as_path(), multiple_tags.as_path()];
    let write = migrate("--write", &paths);
    let stderr = String::from_utf8(write.stderr).unwrap();
    assert!(write.status.success(), "{stderr}");
    assert_eq!(
        stderr.lines().collect::<Vec<_>>(),
        [
            format!(
                "{}:1 Menu tags will also run when the condition is false.",
                loop_menu.display()
            ),
            format!(
                "{}:2 Menu tags will also run when the condition is false.",
                multiple_tags.display()
            ),
        ]
    );
    assert_eq!(
        fs::read_to_string(&loop_menu).unwrap(),
        "#choice\n  #if x\n    * [A]\n  .loop\n"
    );
    assert_eq!(
        fs::read_to_string(&multiple_tags).unwrap(),
        concat!(
            ": intro\n",
            "#choice .onMenu\n",
            "  .between\n",
            "  #if x\n",
            "    * [A]\n",
            "      .onA\n",
            "    * [B]\n",
            "  .after\n",
        )
    );
    assert!(migrate("--check", &paths).status.success());
}

#[test]
fn write_leaves_a_guard_whose_body_contains_an_unterminated_fence() {
    let fixtures = Fixtures::new();
    let source = "? {x} #choice\n  * [A]\n  * ['''unterminated\n";
    let path = fixtures.script("truncated.ktr", source);
    let write = migrate("--write", &[&path]);
    assert_eq!(write.status.code(), Some(1));
    let stderr = String::from_utf8(write.stderr).unwrap();
    assert!(
        stderr.contains(&format!("{}:1:1 KTR_E015", path.display())),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!("{}:3:6 KTR_E012", path.display())),
        "{stderr}"
    );
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn rewriting_the_last_line_inherits_the_previous_line_ending() {
    let fixtures = Fixtures::new();
    let path = fixtures.script("no final newline.ktr", ": intro\r\n? {x} : guarded");
    let write = migrate("--write", &[&path]);
    assert!(write.status.success());
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        ": intro\r\n#if x\r\n  : guarded"
    );
}
