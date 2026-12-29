//! Fondations de robustesse : ce dont l'application a besoin pour survivre à ce qui arrive
//! vraiment — une panique dans un fil de fond, deux instances lancées par erreur, une coupure
//! de courant au milieu d'une écriture, une base abîmée, un service distant qui hoquette.
//!
//! Rien ici ne dépend d'une caisse supplémentaire : uniquement la bibliothèque standard, pour que
//! ces garanties ne puissent pas être perdues par une mise à jour de dépendance.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Port sur lequel la première instance écoute. Un port pris est la preuve qu'une autre instance
/// vit : le système le libère tout seul quand le processus meurt, ce qu'un fichier de verrou ne
/// sait pas faire sans risquer de rester périmé après un plantage.
pub const INSTANCE_PORT: u16 = 47821;

/// Journal des paniques, à la racine des données de l'application.
pub const PANICS_LOG: &str = "panics.log";

/// Au-delà, le journal est replié une fois pour ne pas grossir sans fin.
const LOG_MAX_BYTES: u64 = 1_048_576;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Écrire un fichier de telle façon qu'il soit soit l'ancien, soit le nouveau, jamais un mélange.
///
/// On écrit à côté, on force le disque à prendre les octets (`sync_all`, ce qu'une simple
/// fermeture ne garantit pas), puis on renomme. Le renommage sur le même volume est atomique :
/// une coupure de courant laisse donc l'ancien contenu intact plutôt qu'un fichier tronqué.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let part = sidecar(path, ".partiel");
    {
        let mut file = std::fs::File::create(&part)?;
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()?;
    }
    match swap_in(&part, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&part);
            Err(error)
        }
    }
}

/// Mettre la nouvelle version en place sans jamais perdre l'ancienne avant que la nouvelle y soit.
pub fn swap_in(part: &Path, target: &Path) -> std::io::Result<()> {
    match std::fs::rename(part, target) {
        Ok(()) => Ok(()),
        // Windows refuse de renommer sur un fichier existant et un antivirus peut tenir le fichier
        // une seconde : on écarte l'ancien, on essaie, et on le remet si le second essai échoue.
        Err(_) if target.exists() => {
            let aside = sidecar(target, ".repliee");
            let _ = std::fs::remove_file(&aside);
            std::fs::rename(target, &aside)?;
            match std::fs::rename(part, target) {
                Ok(()) => {
                    let _ = std::fs::remove_file(&aside);
                    Ok(())
                }
                Err(error) => {
                    let _ = std::fs::rename(&aside, target);
                    Err(error)
                }
            }
        }
        Err(error) => Err(error),
    }
}

fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Ajouter une ligne au journal, en le repliant d'abord s'il est devenu trop gros.
pub fn append_log(path: &Path, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::metadata(path)
        .map(|m| m.len() > LOG_MAX_BYTES)
        .unwrap_or(false)
    {
        let old = sidecar(path, ".1");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(path, &old);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{line}");
        let _ = file.flush();
    }
}

/// Combien de paniques ont été vues jusqu'ici, paniques contenues comprises.
pub fn panics_seen(home: &Path) -> u64 {
    std::fs::read_to_string(home.join(PANICS_LOG))
        .map(|text| text.lines().filter(|line| line.contains("PANIQUE")).count() as u64)
        .unwrap_or(0)
}

/// Installer le crochet de panique : au lieu d'un écran qui disparaît sans trace, une ligne datée
/// avec le fil, l'endroit et la trace d'appels.
pub fn install_panic_hook(home: &Path) {
    let log = home.join(PANICS_LOG);
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current()
            .name()
            .unwrap_or("sans-nom")
            .to_string();
        let place = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "lieu inconnu".to_string());
        let message = payload_text(info.payload());
        let trace = std::backtrace::Backtrace::force_capture();
        append_log(
            &log,
            &format!(
                "PANIQUE {} fil={} lieu={} message={}\n{}",
                now_ms(),
                thread,
                place,
                message,
                trace
            ),
        );
    }));
}

fn payload_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        return text.to_string();
    }
    if let Some(text) = payload.downcast_ref::<String>() {
        return text.clone();
    }
    "message illisible".to_string()
}

/// Lancer un fil de fond dont une panique ne peut pas emporter le reste de l'application.
///
/// Sans cela, une panique dans un fil de calcul tue ce fil silencieusement : le service continue de
/// tourner en apparence et ne répond plus jamais. Ici, la panique est attrapée, écrite au journal,
/// et le fil se termine proprement.
pub fn spawn_guarded<F>(name: &'static str, home: PathBuf, work: F) -> std::thread::JoinHandle<()>
where
    F: FnOnce() + Send + 'static,
{
    let log = home.join(PANICS_LOG);
    let inside = log.clone();
    std::thread::Builder::new()
        .name(name.to_string())
        .spawn(move || {
            if let Err(payload) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
                append_log(
                    &inside,
                    &format!(
                        "PANIQUE (contenue) {} fil={} message={}",
                        now_ms(),
                        name,
                        payload_text(&*payload)
                    ),
                );
            }
        })
        .unwrap_or_else(|error| {
            append_log(
                &log,
                &format!(
                    "FIL NON DEMARRE {} fil={} erreur={}",
                    now_ms(),
                    name,
                    error
                ),
            );
            std::thread::spawn(|| {})
        })
}

/// Réessayer une opération qui peut échouer pour une raison passagère, avec une attente qui
/// double à chaque essai et un peu d'aléa pour que plusieurs appels ne retentent pas ensemble.
pub fn with_backoff<T, F>(tries: u32, mut operation: F) -> Result<T, String>
where
    F: FnMut(u32) -> Result<T, String>,
{
    let total = tries.max(1);
    let mut last = String::from("aucun essai effectué");
    for attempt in 0..total {
        match operation(attempt) {
            Ok(value) => return Ok(value),
            Err(error) => {
                last = error;
                if attempt + 1 < total {
                    let base = 250u64 << attempt.min(5);
                    let jitter = (now_ms() % 97) + 1;
                    std::thread::sleep(Duration::from_millis(base + jitter));
                }
            }
        }
    }
    Err(last)
}

/// Issue d'une tentative de prise du verrou d'instance.
pub enum Claim {
    Mine(SingleInstance),
    AlreadyRunning,
}

/// Le verrou lui-même. Le fil d'écoute garde la prise pendant toute la vie du processus : le
/// laisser tomber ne rend donc pas le port, ce qui est exactement ce qu'on veut.
pub struct SingleInstance {
    on_focus: Arc<Mutex<Option<Box<dyn Fn() + Send + Sync>>>>,
}

impl SingleInstance {
    pub fn claim() -> Result<Claim, String> {
        claim_at(INSTANCE_PORT)
    }

    /// Ce qu'il faut faire quand quelqu'un essaie d'ouvrir une seconde fois : montrer la fenêtre
    /// déjà ouverte, plutôt que de laisser l'utilisateur devant une icône qui ne réagit pas.
    pub fn on_focus<F>(&self, action: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        if let Ok(mut slot) = self.on_focus.lock() {
            *slot = Some(Box::new(action));
        }
    }
}

pub fn claim_at(port: u16) -> Result<Claim, String> {
    let address: SocketAddr = format!("127.0.0.1:{port}")
        .parse()
        .map_err(|e| format!("adresse d'instance invalide : {e}"))?;
    match TcpListener::bind(address) {
        Ok(listener) => {
            let _ = listener.set_nonblocking(true);
            let on_focus: Arc<Mutex<Option<Box<dyn Fn() + Send + Sync>>>> = Arc::new(Mutex::new(None));
            let slot = on_focus.clone();
            std::thread::Builder::new()
                .name("instance-unique".to_string())
                .spawn(move || {
                    let mut buffer = [0u8; 64];
                    loop {
                        match listener.accept() {
                            Ok((mut stream, _)) => {
                                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                                let read = stream.read(&mut buffer).unwrap_or(0);
                                let asked = String::from_utf8_lossy(&buffer[..read]).trim().to_string();
                                if asked == "focus" {
                                    if let Ok(slot) = slot.lock() {
                                        if let Some(action) = slot.as_ref() {
                                            action();
                                        }
                                    }
                                }
                                let _ = stream.write_all(b"jarvis\n");
                            }
                            Err(ref error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                                std::thread::sleep(Duration::from_millis(200));
                            }
                            Err(_) => std::thread::sleep(Duration::from_millis(500)),
                        }
                    }
                })
                .map_err(|e| format!("le verrou d'instance n'a pas pu être surveillé : {e}"))?;
            Ok(Claim::Mine(SingleInstance { on_focus }))
        }
        Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
            // Le port peut appartenir à n'importe quel autre programme : on demande qui il est
            // avant de conclure. Refuser de démarrer parce qu'un inconnu occupe un numéro de port
            // serait une panne inventée par nous-mêmes.
            match TcpStream::connect_timeout(&address, Duration::from_millis(600)) {
                Ok(mut stream) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(600)));
                    let _ = stream.write_all(b"focus\n");
                    let mut reply = [0u8; 16];
                    let read = stream.read(&mut reply).unwrap_or(0);
                    let answer = String::from_utf8_lossy(&reply[..read]).trim().to_string();
                    if answer == "jarvis" {
                        Ok(Claim::AlreadyRunning)
                    } else {
                        Err(format!(
                            "le port {port} est tenu par un autre programme ({answer:?}) : je continue sans verrou"
                        ))
                    }
                }
                Err(_) => Err(format!(
                    "le port {port} est occupé mais ne répond pas : je continue sans verrou"
                )),
            }
        }
        Err(error) => Err(format!("port {port} indisponible : {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jarvis-robust-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn atomic_write_leaves_no_half_file() {
        let dir = scratch("atomic");
        let target = dir.join("state.json");
        atomic_write(&target, b"first").unwrap();
        atomic_write(&target, b"second").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "second");
        assert!(!sidecar(&target, ".partiel").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_instance_is_told_apart() {
        let first = claim_at(47911).expect("first claim");
        assert!(matches!(first, Claim::Mine(_)));
        let second = claim_at(47911).expect("second claim");
        assert!(matches!(second, Claim::AlreadyRunning));
    }

    #[test]
    fn a_second_instance_wakes_the_first() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let guard = match claim_at(47912).expect("first claim") {
            Claim::Mine(guard) => guard,
            Claim::AlreadyRunning => panic!("this process must be the first instance"),
        };
        let seen = Arc::new(AtomicBool::new(false));
        let flag = seen.clone();
        guard.on_focus(move || flag.store(true, Ordering::SeqCst));
        std::thread::sleep(Duration::from_millis(300));
        let _ = claim_at(47912).expect("second claim");
        std::thread::sleep(Duration::from_millis(900));
        assert!(seen.load(Ordering::SeqCst), "the first instance was not woken");
    }

    #[test]
    fn a_failing_operation_is_retried() {
        let mut calls = 0;
        let out: Result<i32, String> = with_backoff(3, |_| {
            calls += 1;
            if calls < 3 {
                Err("not yet".to_string())
            } else {
                Ok(42)
            }
        });
        assert_eq!(out.unwrap(), 42);
        assert_eq!(calls, 3);

        let mut tries = 0;
        let failed: Result<(), String> = with_backoff(3, |_| {
            tries += 1;
            Err("always".to_string())
        });
        assert!(failed.is_err());
        assert_eq!(tries, 3);
    }

    #[test]
    fn a_panic_in_a_thread_is_contained_and_written_down() {
        let dir = scratch("panic");
        let home = dir.clone();
        let joined = spawn_guarded("test-panic", home.clone(), move || panic!("broken on purpose"));
        assert!(joined.join().is_ok(), "the panic must be contained");
        let journal = std::fs::read_to_string(home.join(PANICS_LOG)).expect("journal must exist");
        assert!(journal.contains("PANIQUE (contenue)"));
        assert!(journal.contains("broken on purpose"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_log_is_folded_before_it_grows_without_bound() {
        let dir = scratch("rotate");
        let log = dir.join(PANICS_LOG);
        std::fs::write(&log, vec![b'x'; (LOG_MAX_BYTES as usize) + 10]).unwrap();
        append_log(&log, "after folding");
        assert!(log.metadata().unwrap().len() < 200, "the log must have been folded");
        assert!(sidecar(&log, ".1").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
