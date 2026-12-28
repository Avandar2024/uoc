use std::io::Write;
use std::process::{Command, Stdio};

#[test]
#[ignore = "requires installed Ardennes campaign and generated Parquet data"]
fn resume_second_battle_after_opponent_surrender() {
    check_replay(
        "second",
        &["eur/s_03_eur", "eur/s_04_eur_B"],
        b"end\nstart\nsurrender\ndeploy-end\nquit\n",
    );
}

#[test]
#[ignore = "requires installed Ardennes campaign and generated Parquet data"]
fn resume_terminal_conferences_without_new_battles() {
    check_replay(
        "terminal",
        &["eur/s_03_eur", "@c_03_dummy", "@c_04", "@c_05"],
        b"end\nstart\nsurrender\n",
    );
}

fn check_replay(case: &str, route: &[&str], commands: &[u8]) {
    let dir = std::env::temp_dir().join(format!("uoc-route-{case}-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let db = dir.join("campaign.sqlite");
    let run = |mode: &str, level: &str, commands: &[u8]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_uoc-sim-cli"))
            .args([
                "--campaign",
                "_packages/dlc10/data/campaigns/ardennes.usc",
                "--difficulty",
                level,
                mode,
            ])
            .arg(&db)
            .args(route)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(commands).unwrap();
        child.wait_with_output().unwrap()
    };
    let first = run("--new", "classic", commands);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stdout)
    );
    let resumed = run("--resume", "classic", b"quit\n");
    assert!(
        resumed.status.success(),
        "{}",
        String::from_utf8_lossy(&resumed.stdout)
    );
    let output = String::from_utf8(resumed.stdout).unwrap();
    assert!(
        output.contains("Restored campaign settlement | unternnordwind"),
        "{output}"
    );
    assert!(!output.contains("Playing unternnordwind"), "{output}");
    if case == "terminal" {
        assert_eq!(
            output.matches("Restored conference ").count(),
            3,
            "{output}"
        );
        assert!(output.contains("Route Won"), "{output}");
        assert!(!output.contains("Select plan number"), "{output}");
        let original = String::from_utf8(first.stdout).unwrap();
        let approvals = |s: &str| {
            s.lines()
                .filter(|line| line.starts_with("Approved "))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(approvals(&output), approvals(&original));
    } else {
        assert!(output.contains("Stage 2 | 1 victories"), "{output}");
        let original = String::from_utf8(first.stdout).unwrap();
        let roster = |text: &str| {
            text.lines()
                .rev()
                .find(|line| line.starts_with("Returning HQs "))
                .unwrap()
                .to_owned()
        };
        assert_eq!(roster(&output), roster(&original));
        assert!(
            output
                .split_once("Playing massifcentral")
                .unwrap()
                .1
                .contains("revision 1"),
            "{output}"
        );
    }
    assert!(!run("--resume", "hard", b"quit\n").status.success());
    std::fs::remove_dir_all(dir).unwrap();
}
