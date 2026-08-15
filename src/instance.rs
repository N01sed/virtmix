//! Un seul VirtMix a la fois.
//!
//! Depuis que fermer la fenetre RANGE l'appli au lieu de la quitter, le doublon est
//! devenu facile : la console est invisible, on reclique sur l'icone du bureau, et
//! deux VirtMix se disputent le meme pupitre — deux icones dans la barre, deux
//! applications du profil, deux enregistrements concurrents.
//!
//! Le verrou est un **socket du namespace abstrait de Linux**, et non un fichier :
//! le noyau libere l'adresse a la mort du processus, quelle qu'en soit la cause. Il
//! n'y a donc pas de verrou perime a detecter, pas de PID a verifier, pas de fichier
//! a nettoyer apres un plantage — les trois pieges habituels de l'exercice.
//!
//! Le meme socket porte la reponse a la 2e invocation : etre contacte veut dire
//! « quelqu'un a relance VirtMix », et la console se remontre. C'est ce que
//! l'utilisateur voulait en recliquant.

use std::io::Write;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::sync::OnceLock;

use crate::AppWindow;

/// Le verrou de l'instance courante. Tant qu'il vit, l'adresse est prise.
pub struct Lock(Option<UnixListener>);

/// Ce qui tient l'adresse pour toute la duree du processus (cf. `listen`).
static VERROU: OnceLock<UnixListener> = OnceLock::new();

/// Prend le verrou.
///
/// `None` = une autre instance tourne et vient d'etre priee de se montrer : il faut
/// se retirer sans rien toucher. `Some` = on demarre, et il faut garder le verrou
/// en vie (le passer a `listen`).
pub fn claim() -> Option<Lock> {
    let Ok(addr) = address() else {
        // Sans adresse constructible on ne sait pas se coordonner. Demarrer est
        // moins grave que refuser de demarrer.
        return Some(Lock(None));
    };

    match UnixListener::bind_addr(&addr) {
        Ok(listener) => Some(Lock(Some(listener))),
        Err(_) => {
            // L'adresse est prise. Si quelqu'un repond, c'est bien une instance
            // vivante : on la reveille et on s'efface.
            match UnixStream::connect_addr(&addr) {
                Ok(mut flux) => {
                    let _ = flux.write_all(b"show");
                    None
                }
                // Adresse prise mais personne au bout : le noyau ne devrait jamais
                // laisser ca arriver avec le namespace abstrait. Dans le doute, on
                // demarre — sans verrou, mais l'appli fonctionne.
                Err(_) => Some(Lock(None)),
            }
        }
    }
}

/// Ecoute les invocations suivantes et rappelle la console a chaque fois.
///
/// Sur un thread dedie : `accept` bloque, et la boucle d'evenements ne doit jamais
/// l'attendre. Le contenu du message n'a aucune importance — c'est le fait d'etre
/// contacte qui porte la demande.
pub fn listen(lock: Lock, ui: slint::Weak<AppWindow>) {
    let Some(listener) = lock.0 else { return };

    // Le verrou doit vivre aussi longtemps que le PROCESSUS, pas que le thread : le
    // laisser tomber rouvrirait la porte a une 2e instance. On en garde donc un
    // exemplaire ici, et on n'envoie qu'une copie a l'ecoute.
    let ecoute = listener.try_clone();
    let _ = VERROU.set(listener);

    let Ok(ecoute) = ecoute else { return };
    let spawned = std::thread::Builder::new()
        .name("instance".into())
        .spawn(move || {
            for flux in ecoute.incoming() {
                drop(flux);
                // Repasser par la boucle : les objets Slint n'appartiennent pas a
                // ce thread.
                let _ = ui.upgrade_in_event_loop(|ui| ui.invoke_show_requested());
            }
        });
    // Sans ce thread, le verrou tient toujours (une 2e instance se retirera), mais
    // elle ne pourra plus faire revenir la fenetre. On le dit plutot que de laisser
    // un clic sans effet.
    if let Err(e) = spawned {
        eprintln!("virtmix: surveillance des instances indisponible : {e}");
    }
}

/// L'adresse du verrou.
///
/// Le namespace abstrait est partage par toute la MACHINE, pas par utilisateur : un
/// nom fixe ferait qu'une session voisine empecherait la notre de demarrer.
/// `XDG_RUNTIME_DIR` (`/run/user/<uid>`) identifie la session, et c'est deja
/// l'endroit ou l'on aurait pose un fichier verrou.
fn address() -> std::io::Result<SocketAddr> {
    let session = std::env::var("XDG_RUNTIME_DIR")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default();
    SocketAddr::from_abstract_name(format!("virtmix-console{session}").as_bytes())
}
