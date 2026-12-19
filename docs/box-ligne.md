# Niveau du dernier plein avant l'entrée des stands (0.61.0, directive P2)

Objectif (P2 et précision du contre-audit 0.60.2) : le niveau d'énergie à régler pour le **dernier plein** doit être le même juste avant l'entrée des stands et à l'entrée. Il faut distinguer la ligne, l'entrée dans la voie et le ravitaillement réel. La position du box par rapport à la ligne s'apprend sur deux arrêts antérieurs distincts et concordants. Les pleins intermédiaires ne sont pas jugés ici.

## Ce que disent les mesures (contestation argumentée de l'hypothèse de départ)

P2 supposait que le tour manquant venait de la position de l'arrêt par rapport à la ligne. Sur le corpus, ce n'est pas le cas :

| Course | Box (part du tour, immobile au ravitaillement) | Côté |
|---|---|---|
| Imola 11 nov. 20:16 (Peugeot) | 0,989 | avant la ligne |
| Imola 12 nov. 12:16 (Peugeot) | 0,973 | avant la ligne |
| Imola 12 nov. 16:17 (Alpine) | 0,947 | avant la ligne |
| Bahreïn 12 nov. 21:41 (Cadillac) | 0,028 | après la ligne |
| Monza 18 nov. 20:10 (Cadillac) | 0,005 | après la ligne |
| Monza 18 nov. 21:39 (Cadillac) | 0,011 | après la ligne |

Des deux côtés, la distance restante après l'arrêt reste à moins de 0,05 tour d'un nombre entier (déjà établi en 0.43). La position seule ne fait donc pas manquer un tour. Trois causes réelles expliquent l'écart entre la ligne et l'entrée :

1. **La ligne franchie dans la voie était comptée une seconde fois** (Monza, ligne entre l'entrée de la voie et le box). L'écran recalculait alors avec un tour de moins : à Monza 20:10, 58,6 % s'affichaient après une consigne de 64 % à l'entrée, et 53,6 % après 59 % à Monza 21:39. C'est la cause du « 54 % annoncés pour 58 % nécessaires » noté le 18 nov. **Corrigé.**
2. **La consommation n'était pas la même à la ligne et à l'entrée.** La ligne prenait la moyenne récente, l'entrée max(moyenne récente, médiane de course), selon la règle 0.43. **Corrigé** : la ligne prend désormais la même valeur pour le dernier plein.
3. **Les tours restants oscillent de ±1 tour près de la limite** (chrono converti en tours). **Pas corrigé** : la correction à l'entrée est conservée et l'écran le signale (voir Limites).

## Ce qui est construit

- `analysis/pit_box.rs` :
  - Box d'un arrêt : médiane de la part du tour pendant l'immobilité, ravitaillement réel exigé (+2 points d'énergie). Côté de la ligne : le tour a changé entre l'entrée et l'arrêt. Un simple passage dans la voie n'apprend rien.
  - `learn` : même circuit, longueur à 0,5 % près, courses **antérieures** seulement. Une course réimportée ou rejouée compte une fois (dédoublonnage par séance et par arrêt identique). Deux box différents dans une même course font un conflit. Les deux dernières courses doivent concorder (même côté, écart ≤ 0,03 tour), sinon le niveau reste provisoire avec sa raison. Le seuil n'a pas été abaissé.
- `race_engineer.rs` :
  - Au passage de ligne, le dernier plein se calcule sur les tours après l'arrêt corrigés de la position du box (`BoxPos::laps_after`), avec la consommation retenue à l'entrée.
  - À l'entrée des stands, distance exacte moins le trajet jusqu'au box (`to_box`).
  - Une ligne franchie dans la voie après l'annonce d'entrée garde le dernier appel (une seule annonce, ligne comptée une fois). `on_pit_exit` réarme l'annonce.
  - Le message dit « , comme annoncé » quand le chiffre de l'entrée est celui de la ligne.
  - Sans box appris, la radio ajoute « Chiffre définitif à l'entrée des stands. » et l'écran affiche « MFD 64 %, à confirmer ».
  - Un box vu en course différent de celui appris repasse le niveau en provisoire.
- `live_coach.rs` : enregistre le box de chaque arrêt réel et le transmet à l'ingénieur. `service::pit_box_knowledge` apprend depuis les `.apexlmu` d'origine des courses LMU antérieures du circuit (rien en base). `monitor.rs` journalise « ingénieur : box appris … » ou « box non appris (raison) ».
- Banc (`engineer_replay::replay_with_box`) : écran juste avant l'entrée, consigne à l'entrée, niveaux affichés dans la voie jusqu'au ravitaillement. Écart décomposé en distance `(tours entrée − tours avant) × conso` et consommation `(tours avant + marge) × (conso entrée − conso avant)`. `ReplayReport::judged_stops()` est la seule porte pour juger un plein (arrivée prouvée **et** relais sans autre plein).
- `real_corpus` : nouvelle règle « niveau affiché changé dans la voie avant le ravitaillement ». Avec la correction 1 désactivée, elle signale les deux courses de Monza ; avec la correction, rien.

## Tableau par arrêt (13 séances du corpus)

Sept séances n'ont aucun arrêt : 6 iRacing (gelé) et les essais d'Imola du 12 nov. 10:10. Les six courses LMU ont un arrêt chacune, rejouées dans l'ordre chronologique, chacune n'apprenant que des précédentes.

| Course | Box observé | Courses antérieures admissibles | Mode | Avant l'entrée | À l'entrée | Écart (distance / conso) | Suffisance | Exclusions |
|---|---|---|---|---|---|---|---|---|
| Imola 11 nov. 20:16 | 0,989 avant | 0 | provisoire | — | — | — | non jugée | fin de chrono non enregistrée (avant 0.38) : l'ingénieur ne calcule pas de plein |
| Imola 12 nov. 12:16 | 0,973 avant | 1 | provisoire | — | — | — | non jugée | idem |
| Bahreïn 12 nov. 21:41 | 0,028 après | 0 | provisoire | — | — | — | non jugée | idem |
| Imola 12 nov. 16:17 | 0,947 avant | 2 (0,989 et 0,973) | **appris 0,981 avant** | — | — | — | non jugée | idem ; box vu à 0,034 de l'appris (> 0,03) : repassé provisoire en course (autre voiture, Alpine) |
| Monza 18 nov. 20:10 | 0,005 après | 0 | provisoire | 64 % (0.60.2 : 63) | 64 % « comme annoncé » | +0,07 / −0,09 point | 0,64 tour d'avance (cible 0,3–0,8) | — |
| Monza 18 nov. 21:39 | 0,011 après | 1 (20:10) | provisoire | 63 % (0.60.2 : 62) | 59 % | −4,25 / +0,13 point | non jugée | arrivée non prouvée (fin d'enregistrement tronquée) |

Avant la 0.61, l'écran changeait dans la voie : 58,6 % à Monza 20:10, 53,6 % à Monza 21:39. Il ne change plus.

À Monza 21:39, l'écart de −4,25 points vient de la distance : 14 tours restants à la ligne, 13,01 à l'entrée, effet de l'oscillation des tours restants (cause 3). Une ligne plus tôt, au tour 19, la radio annonçait 72 % pour la même raison. L'entrée corrige, comme prévu.

**Le mode appris n'est vérifiable sur aucun arrêt réel.** Le seul arrêt où un box était appris (Imola 16:17) date d'avant la 0.38 : sans fin de chrono, il n'y a aucun calcul de plein à comparer. En plus, la voiture change et le box avec elle. Les deux arrêts de Monza où l'ingénieur calcule sont en mode provisoire (0 puis 1 course antérieure). Le mode appris n'est démontré que par les tests synthétiques ci-dessous.

## Tests (chiffres fixés)

- `pit_box` :
  - `learns_only_from_two_distinct_concordant_earlier_races` : doublon de course ignoré, séance future ignorée, autre tracé ignoré ;
  - `a_box_change_or_a_conflict_keeps_the_estimate_provisional` ;
  - `laps_after_the_stop_on_both_sides_of_the_line` ;
  - `a_pit_lane_transit_teaches_nothing`.
- `race_engineer` :
  - `same_setting_before_and_at_pit_entry_once_the_box_is_learned` : box à 0,008 après la ligne avec entrée à 0,97, box à 0,96 avant la ligne avec entrée à 0,90, même réglage arrondi ;
  - `unknown_box_stays_provisional_and_a_real_change_is_still_corrected` ;
  - `last_stop_line_setting_uses_the_fill_consumption` : 4,32 récent, 4,36 retenu, 64 % ;
  - `a_box_change_in_the_race_makes_the_line_setting_provisional` ;
  - `the_line_crossed_in_the_pit_lane_is_counted_once` ;
  - `a_drive_through_keeps_the_planned_stop_and_its_entry_call` : une seule annonce d'entrée par arrêt.
- `real_corpus::fuel_verdict_stops_at_the_flag_and_at_the_next_refuel` :
  - `judged_stops()` donne 1 arrêt (course réelle) et seulement le second arrêt quand un plein est ajouté ;
  - **invariance du relais intermédiaire** : si seul le volume du plein suivant change (+10 % puis +25 %), la distance, l'énergie consommée, la consommation et le besoin du premier relais restent identiques.
- Mutations vérifiées une par une, chacune fait échouer au moins un test : préservation dans la voie retirée, `to_box` retiré à l'entrée, remise à zéro de `on_pit_exit` retirée, consommation du plein retirée à la ligne, `laps_after` retiré.

## Instantanés modifiés (`real_corpus`, voulu)

- **Monza 20:10** :
  - « Box, box, ce tour. » reçoit « Chiffre définitif à l'entrée des stands. » ;
  - « Toujours en piste » passe de 63 à 64 % (même consommation qu'à l'entrée) ;
  - l'entrée devient « …64 %, comme annoncé… » ;
  - nouveaux champs de l'arrêt : avant / entrée / box / décomposition.
- **Monza 21:39** :
  - « Box, box » reçoit « Chiffre définitif… » ;
  - « Toujours en piste » passe de 62 à 63 % ;
  - nouveaux champs.
- Aucun plein, marge ou chiffre de fin de course ne change. Les autres séances sont identiques.

## Limites

- L'oscillation de ±1 tour des tours restants près de la limite n'est pas corrigée. L'entrée des stands reste la consigne qui fait foi, et l'écran dit « à confirmer » tant que le box n'est pas appris.
- Le box est appris par circuit, pas par voiture ni par équipe (Imola : Peugeot 0,98, Alpine 0,95). Un box vu différent repasse en provisoire pendant la course ; le changement de voiture n'est pas encore une clé d'apprentissage.
- Pleins intermédiaires inchangés (`pit_fill` en tours entiers), hors périmètre.
- Rien n'est vérifié en jeu : uniquement des relectures et des tests synthétiques.

## Contrôle à faire par Alex (prochaine course LMU)

1. Noter le niveau affiché juste avant l'entrée des stands (« Box, box, ce tour » et la tuile « MFD … ») et celui annoncé à l'entrée.
2. Vérifier que l'écran ne change pas entre l'entrée de la voie et le ravitaillement.
3. Rouler jusqu'au tour du drapeau, puis quelques secondes après.
4. Garder l'enregistrement `.apexlmu` et le journal d'Apex (`%LOCALAPPDATA%\app.apexcompanion.desktop\logs`, lignes « ingénieur : box … » et `coach :`) pour les verser au corpus.

Captures : `docs/audit/strategie-0.61/au-volant-provisoire.png` (box non appris) et `au-volant-appris.png`.
