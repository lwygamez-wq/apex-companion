---
paths:
  - "crates/apex-core/src/setup.rs"
  - "crates/apex-core/src/connectors/lmu_probe.rs"
  - "crates/apex-core/src/analysis/{setup_diag,setup_memory,setup_trial}.rs"
  - "src/components/Setup*"
---

# Pièges : Setups, pneus et hauteur de caisse

- Températures pneus LMU (calibration 20 nov., `docs/calibration-setup.md`) : les 3 zones `mTemperature` = surface (bougent de 5–8 °C entre appui et ligne droite), `mTireCarcassTemperature` = carcasse (inerte, monte sur 5–8 tours), surface 20–30 °C sous la carcasse. Relevés du HUD (Monza, 20 nov., 2 relevés) : température affichée par le jeu ≈ (carcasse + moyenne des 3 zones de la couche interne) / 2, à 1,4 °C près ; colonne « Échelle du jeu (estimée) » depuis la 0.42 (`setup_diag::game_scale_c`). Hypothèse : jamais d'écart à l'idéal de 92 °C affiché (ni surface ni estimation) tant qu'un 3e relevé n'a pas confirmé la formule et que la comparaison du jeu n'est pas prouvée.
- Hauteur de caisse LMU : pas de signal de contact du fond plat ; pointes isolées sous 5 mm (≤ 17 échantillons par course, jusqu'à −3,4 mm) = bruit. Ne jamais écrire « talonnage » ; point bas = 1er centile par tour. À Monza, points bas en ligne droite (appui aéro).
- Diagnostic setup : lit le `.apexlmu` d'origine (rien en base). Tours filtrés comme la stratégie (`setup_diag::usable`). Équilibre = lacet / (vitesse × volant) rapporté aux courbes douces (2–6 m/s²) de la même tranche de 50 km/h ; signe volant/lacet calé sur la séance.
- Mémoire d'essais setup (0.50) : relue dans les `.apexlmu` (rien en base). Attribuable seulement si un seul réglage (ou une paire de roues d'un essieu) a changé ; validé seulement si l'effet dépasse 2 erreurs types et 1 °C dans le sens attendu (`setup_trial::axle_effect`). Corpus : la paire de Monza 18 nov. est non attribuable (9 réglages changés), aucun changement validé. Pression à froid au cran 0 sur 0–36 sur toutes les courses : pas d'essai « plus basse ».
