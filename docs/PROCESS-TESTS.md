# Processus de Tests & Anti-Bugs (Post-Mortem Rounds 1–9)

Ce document formalise les règles obligatoires suite aux bugs rencontrés lors de l'intégration de Computer Use (symbole fantôme `clipboard::read_text` E0425 sous MSVC, imports inutilisés `UiaNode`/`MockDesktopBackend`, lints `clippy`, et preuves `rustc` mono-fichier).

## Règles Obligatoires
1. **Preuves `cargo` uniquement** : `rustc` sur un fichier isolé ne prouve rien (ni types inter-modules, ni `#[cfg(windows)]`, ni `lib.rs`). Seuls `cargo test` et `cargo clippy` font foi.
2. **Double cible Linux + Windows MSVC** : Les deux jobs CI (`computer-use` Linux et `computer-use-windows` MSVC) doivent être **VERTS** avant toute déclaration « terminé ».
3. **`clippy --no-deps -p <crates> -- -D warnings` vert avant push** : Tout `#[allow(...)]` nouveau doit être ciblé sur une seule fonction, justifié en commentaire, jamais global.
4. **Existence d'API vérifiée** : `git grep "pub fn <nom>"` avant tout appel inter-modules. Zéro symbole inventé.
5. **Test de régression par bug** : Chaque bug corrigé s'accompagne d'un test de régression nommé et commité avec le correctif.
6. **Compteurs de tests** : Vérifier les compteurs de tests par crate avant/après intégration ; toute baisse bloque le merge.
7. **Logs d'abord** : Un job rouge se diagnostique par ses logs, jamais en élargissant un `allow` ou en rétrécissant un job.
8. **Vocabulaire honnête** : « En cours » tant que la CI n'est pas verte ; « terminé » uniquement avec jobs verts + preuves.
