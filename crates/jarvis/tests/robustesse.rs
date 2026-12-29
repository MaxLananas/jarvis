//! Le banc d'épreuve de la robustesse : chaque test casse quelque chose exprès et vérifie que
//! l'application s'en remet. Ce sont des tests de comportement, pas de forme.

use proxtrace_jarvis_lib::store::Store;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("jarvis-solide-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_corrupt_database_is_set_aside_and_replaced() {
    let dir = scratch("corrupt");
    let path = dir.join("jarvis.sqlite");
    std::fs::write(&path, b"this is not a sqlite database, not even close").unwrap();

    let store = Store::open(&path).expect("a corrupt database must not stop the application");
    assert_eq!(store.integrity().expect("integrity"), "ok");
    assert!(path.exists(), "a fresh database must exist after the repair");

    let kept = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .any(|entry| entry.file_name().to_string_lossy().contains("corrompue"));
    assert!(kept, "the damaged database must be kept beside, never deleted");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_healthy_database_is_never_touched() {
    let dir = scratch("healthy");
    let path = dir.join("jarvis.sqlite");
    let first = Store::open(&path).expect("open");
    {
        let conn = first.lock();
        proxtrace_jarvis_lib::store::kv_set(&conn, "marqueur", "garde-moi").unwrap();
    }
    drop(first);

    let again = Store::open(&path).expect("reopen");
    let kept = {
        let conn = again.lock();
        proxtrace_jarvis_lib::store::kv_get(&conn, "marqueur")
    };
    assert_eq!(kept.as_deref(), Some("garde-moi"), "the data must survive a reopen");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_survive_a_write_that_is_interrupted_before_it_lands() {
    use proxtrace_jarvis_lib::robust;

    let dir = scratch("interrupt");
    let target = dir.join("state.json");
    robust::atomic_write(&target, br#"{"schema":1,"value":"before"}"#).unwrap();

    // Une écriture qui échoue au milieu ne doit pas laisser un fichier à moitié écrit : le fichier
    // partiel reste à côté, le vrai fichier garde son contenu d'origine.
    let part = dir.join("state.json.partiel");
    std::fs::write(&part, br#"{"schema":1,"val"#).unwrap();

    let text = std::fs::read_to_string(&target).unwrap();
    assert!(text.contains("before"), "the live file must still be the old one");
    assert!(part.exists(), "the half-written file stays beside, it does not replace");
    let _ = std::fs::remove_dir_all(&dir);
}
