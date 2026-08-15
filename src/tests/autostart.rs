use super::*;

#[test]
fn l_entree_lance_le_binaire_courant_range() {
    let e = entry("/home/moi/.local/bin/virtmix");
    // Le chemin est celui de l'executable qui tourne, pas un nom devine : le
    // binaire peut etre installe ailleurs, ou lance depuis `target/`.
    assert!(e.contains("Exec=/home/moi/.local/bin/virtmix --tray"), "{e}");
    // Range : ouvrir la console en grand a chaque session serait insupportable.
    assert!(e.contains("--tray"));
    assert!(e.starts_with("[Desktop Entry]"));
    assert!(e.contains("Type=Application"));
}
