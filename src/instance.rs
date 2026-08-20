//! Un seul VirtMix a la fois.
//!
//! Depuis que fermer la fenetre RANGE l'appli, le doublon est facile : la console
//! est invisible, on reclique sur l'icone du bureau, et deux VirtMix se disputent le
//! meme pupitre.
//!
//! Le verrou est un socket du namespace abstrait de Linux, et non un fichier : le
//! noyau libere l'adresse a la mort du processus, quelle qu'en soit la cause. Pas de
//! verrou perime a detecter, pas de PID a verifier, pas de fichier a nettoyer apres
//! un plantage — les trois pieges habituels.
//!
//! Le meme socket porte la reponse a la 2e invocation : etre contacte veut dire
//! « quelqu'un a relance VirtMix », et la console se remontre.

use std::io::Write;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::sync::OnceLock;

use crate::AppWindow;

/// Tant qu'il vit, l'adresse est prise.
pub struct Lock(Option<UnixListener>);

/// Ce qui tient l'adresse pour toute la duree du processus (cf. `listen`).
static VERROU: OnceLock<UnixListener> = OnceLock::new();

/// `None` = une autre instance tourne et vient d'etre priee de se montrer : se
/// retirer sans rien toucher. `Some` = on demarre, et le verrou doit rester en vie.
pub fn claim() -> Option<Lock> {
    let Ok(addr) = address() else {
        // Sans adresse constructible on ne sait pas se coordonner : demarrer est
        // moins grave que refuser de demarrer.
        return Some(Lock(None));
    };

    match UnixListener::bind_addr(&addr) {
        Ok(listener) => Some(Lock(Some(listener))),
        Err(_) => {
            // Adresse prise : si quelqu'un repond, c'est une instance vivante.
            match UnixStream::connect_addr(&addr) {
                Ok(mut flux) => {
                    let _ = flux.write_all(b"show");
                    None
                }
                // Personne au bout : le noyau ne devrait jamais laisser ca arriver
                // avec le namespace abstrait. Dans le doute on demarre, sans verrou.
                Err(_) => Some(Lock(None)),
            }
        }
    }
}

/// Sur un thread dedie : `accept` bloque, et la boucle d'evenements ne doit jamais
/// l'attendre. Le contenu du message n'a aucune importance — c'est le fait d'etre
/// contacte qui porte la demande.
pub fn listen(lock: Lock, ui: slint::Weak<AppWindow>) {
    let Some(listener) = lock.0 else { return };

    // Le verrou doit vivre aussi longtemps que le PROCESSUS, pas que le thread : le
    // laisser tomber rouvrirait la porte a une 2e instance.
    let ecoute = listener.try_clone();
    let _ = VERROU.set(listener);

    let Ok(ecoute) = ecoute else { return };
    let spawned = std::thread::Builder::new()
        .name("instance".into())
        .spawn(move || {
            for flux in ecoute.incoming() {
                drop(flux);
                // Les objets Slint n'appartiennent pas a ce thread.
                let _ = ui.upgrade_in_event_loop(|ui| ui.invoke_show_requested());
            }
        });
    // Sans ce thread le verrou tient toujours, mais une 2e invocation ne fera plus
    // revenir la fenetre : on le dit, plutot que de laisser un clic sans effet.
    if let Err(e) = spawned {
        eprintln!("virtmix: surveillance des instances indisponible : {e}");
    }
}

/// Le namespace abstrait est partage par toute la MACHINE, pas par utilisateur : un
/// nom fixe ferait qu'une session voisine empecherait la notre de demarrer.
fn address() -> std::io::Result<SocketAddr> {
    let session = std::env::var("XDG_RUNTIME_DIR")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default();
    SocketAddr::from_abstract_name(format!("virtmix-console{session}").as_bytes())
}
