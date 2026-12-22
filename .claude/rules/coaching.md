---
paths:
  - "crates/apex-core/src/live_coach.rs"
  - "crates/apex-core/src/service.rs"
  - "crates/apex-core/src/tracks.rs"
  - "crates/apex-core/src/trackdb.rs"
  - "crates/apex-core/src/analysis/{attack,braking,compare,corners,insights,offtrack,phases,references,regularity,risk,session,surface}.rs"
  - "crates/apex-core/tests/analysis_e2e.rs"
  - "src/lib/{braking,compareView,mapLabels,voice}*"
  - "src/components/{Attack,Corner,Insight,Risk,TrackMap}*"
---

# Pièges : Coaching, virages, références et radio

- Vibreurs : distance point-segment au bord (points relevés jusqu'à 7–9 m du bord).
- Radio (0.59) : chaque `Cue` porte son chiffre (m ou km/h) ; `Line` = « pas de cause isolée », aucune consigne inventée ; même consigne + mêmes chiffres = pas répétée (seul le chrono) ; point de freinage = `braking.brake_gap_m`.
- Coach en course : `race_voice` ne laisse passer que l'ingénieur, les sorties répétées et les changements de référence (pas de conseil de freinage contre un tour d'essais).
- Phases de virage (`analysis/phases.rs`, 0.40) : bornes de la référence, la somme des phases égale `time_delta_s` (vérifié par `real_corpus`). Le temps s'accumule souvent après l'erreur (corde lente payée en sortie) : dire « perdu en sortie », pas « erreur en sortie ». Chaque conseil reçoit la preuve « Temps par phase » ; si moins de 30 % de la perte est dans les phases attendues par sa cause (`expected_phases`), sa confiance baisse d'un cran avec la raison (13 conseils sur le corpus en 0.40).
- Ce que l'ingénieur a dit : journal d'Apex (`%LOCALAPPDATA%\app.apexcompanion.desktop\logs`, lignes `coach :`).
- Freinage comparé (0.58) : seuils `BRAKE_ON` 10 %, pic 20 %, égalité sous 5 m / 1 km/h ; corpus : 134 virages sur 166 mesurés, 19 ambigus, 13 sans freinage ; `real_corpus` refuse un écart sans les deux points.
- Bibliothèque de références (0.48) : élue à chaque import et au démarrage (`refresh_references`, idempotent), tour repéré par (séance, numéro) car un recalcul change les identifiants. Ordre d'analyse : référence manuelle ou importée, puis bibliothèque, puis meilleur tour de la séance. Une référence d'une autre séance doit charger sa trace (virages, carte de risque) : corrigé en 0.48. `real_corpus` vérifie la stabilité à la relecture et qu'aucune référence ne vient d'un tour non propre.
