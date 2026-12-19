# Tours annoncés à l'approche du drapeau (0.60)

Directive P1 (directeur produit, Notion) : vérifier, course par course, si l'ingénieur annonce le bon nombre de tours aux cinq derniers passages de ligne, sans lire le futur.

## Règle de l'arrivée (course au temps)

Le drapeau tombe au premier passage du **leader général** une fois le chrono à zéro ; chaque pilote finit à son passage suivant. Une fin de fichier ou un chrono à zéro ne prouve pas l'arrivée.

`analysis/flag.rs::prove_finish` :

1. Chrono à zéro `T0` = médiane de `et + time_remain_s` des tours enregistrés (Apex 0.38+). Sans valeur : non jugé.
2. Pour chaque passage du pilote après `T0` : passage du leader = le pilote lui-même s'il est 1er, sinon `et − ApexTimeBehindLeader` s'il est dans le même tour. Pilote doublé ou écart absent : non jugé.
3. Arrivée = premier passage dont le passage du leader est ≥ `T0`. Si l'enregistrement s'arrête avant : « fin tronquée ou abandon », non jugé.
4. Hors catégorie la plus rapide : non jugé (le leader général n'est pas dans la catégorie, son écart n'est pas enregistré).

## Banc

`engineer_replay` rejoue l'enregistrement dans l'ordre à travers `LiveCoach` + `Engineer` et garde, à chaque passage, les tours restants calculés (`at_line`) et la dernière phrase dite. `flag::review` garde les 5 derniers passages avant l'arrivée prouvée : annoncé, réel, écart signé (annoncé − réel ; négatif = sous-estimation). C'est un **calcul rejoué**, pas le journal de la radio.

`real_corpus` : aucun verdict sans arrivée prouvée, aucune sous-estimation (`under > 0` fait échouer). Le débrief l'affiche (« Fin de course : tours annoncés »).

## Résultats sur le corpus (13 séances)

| Séance | Avant 0.60 | Après |
|---|---|---|
| Monza 18 nov. 20:10 (Cadillac) | arrivée prouvée (tour 37, leader 1,2 s avant toi, 151 s après zéro) ; 4 exacts, 1 **sans chiffre** au dernier passage (chrono −55 s) | 5 exacts sur 5 |
| Monza 18 nov. 21:39 | non jugé : fin tronquée (dernier tour enregistré à 68 s de zéro) | idem |
| Imola 11–12 nov. ×3, Bahreïn 12 nov. | non jugé : fin de chrono non enregistrée (avant 0.38) | idem |
| Imola essais 12 nov. | pas une course | idem |
| 6 séances iRacing | gelé | idem |

Courses exploitables : 1. Sous-estimations : 0 avant, 0 après. Surestimations : 0. Le seul défaut reproductible : après la fin du chrono, `race_laps_left` ne donnait plus rien (le jeu envoie 0 s) alors qu'il restait un tour.

## Correctif

`live_coach.rs` : l'heure de fin du chrono (`chrono_zero_et`) est retenue tant que le chrono est positif ; une fois à zéro, le temps restant devient `zéro − maintenant` (négatif) et `laps_to_flag` compte le passage du leader. Il renvoie « rien » une fois l'arrivée passée (plus d'annonce de tour). Même calcul que la version avant zéro (test `laps_left_after_the_chrono_ended`). Hors catégorie la plus rapide : inchangé (rien après la fin du chrono, écart au leader général inconnu ; test `hypercar_class_comes_from_the_live_session`).

## Tests déterministes (`analysis/flag.rs`)

- leader 1 s après zéro → arrivée à ton passage suivant ;
- leader 1 s avant zéro → un tour de plus ;
- leader = toi → arrivée au premier passage après zéro ;
- pilote doublé, fin tronquée, abandon, ancien fichier → jamais jugés.

## Limites

- Une seule course exploitable : le correctif est prouvé sur 1 passage réel (tour 36 de Monza 20:10).
- Les annonces journalisées (journal du 21 nov.) ne sont pas recoupées : il faut l'enregistrement `.apexlmu` de la même course.
- Hypothèse : `mTimeBehindLeader` est l'écart au leader **général** (cohérent sur Monza 20:10, non vérifié en multiclasse).
- Le débrief rejoue sans temps d'arrêt ; le banc `real_corpus` avec le temps mesuré. Même résultat sur Monza 20:10.
- Aucune promesse de finir sur le plein : seul le compte de tours est vérifié.

## À contrôler par Alex en piste

Course au temps LMU en Hypercar : au passage qui suit la fin du chrono, l'ingénieur doit encore donner « 1 tour » si le leader n'a pas encore passé la ligne ; puis verser le `.apexlmu` et le journal au corpus.

## Contre-audit de la 0.60 et 0.60.1 (19 déc. 2026)

Trois observations du directeur produit (Notion, « Contre-audit P1 »), examinées une par une sur le corpus.

1. **« Annoncé » désignait un calcul** : confirmé. Sur Monza 20:10, les 5 chiffres sont calculés par l'ingénieur rejoué, et aucune phrase radio n'est associée à ces passages. Corrigé : le débrief dit « calculés » et « l'ingénieur comptait ». Il rappelle que seul le journal de la même course dit ce qui a été entendu. Champs renommés `computed` et `replayed_line`. Un passage sans calcul reste « sans chiffre », ce n'est pas un échec.
2. **Le chrono avant le premier passage est reconstruit à partir du premier relevé (futur)** : exact dans le code, mais **contesté** sur le fond, chiffres à l'appui.
   - La fin du chrono (`mEndET`) est une constante de séance : 3727,00 s sur les 37 relevés de Monza 20:10, 3724,00 s sur les 35 de 21:39, au centième près.
   - En direct, le jeu la donne à chaque échantillon dès le départ.
   - Je l'ai testé : rejeu sans elle avant le premier passage → plein demandé à 68 % au lieu de 72 % et deux sous-estimations fictives sur Monza 20:10. Le rejeu « strictement causal » s'éloigne du direct.
   - Le calcul est donc conservé et documenté. L'écart au leader n'est, lui, jamais lu dans le futur.
   - Le test demandé est ajouté : même course coupée au tour 20, mêmes calculs, mêmes pleins et mêmes phrases avant le tour 20.
3. **Tours réels et pleins mesurés jusqu'au dernier passage enregistré** : confirmé.
   - Aucun effet sur le corpus actuel : chaque enregistrement s'arrête au drapeau.
   - Monza 21:39 voyait pourtant son plein jugé (règle 0,3–0,8 tour) contre une arrivée non prouvée.
   - Correctif : les vérités du rejeu s'arrêtent à l'arrivée prouvée (`finish_proven`). Sans arrivée prouvée, rien n'est retiré du banc, mais les mesures sont marquées « non évaluables » et la règle de plein ne s'applique pas. Effet sur le corpus : seule Monza 21:39 sort de la règle de plein.
   - `flag.rs` vérifie que le compteur de tours avance d'exactement 1 : un passage manquant ou en double fait passer la course en « non jugé ». Les tours courus se comptent sur le compteur du jeu.

Tests 0.60.1 :
- `analysis::flag::missing_duplicated_or_extra_crossings` : tour de décélération sans effet, passage manquant et doublon non jugés, calcul sans phrase jugé, silence non compté comme échec.
- `real_corpus::replay_ignores_what_follows_the_flag_and_never_reads_ahead`, sur la vraie course de Monza 20:10 :
  - tour de décélération ajouté : mêmes verdicts de fin, mêmes pleins jugés, mêmes tours réels ;
  - fin tronquée 30 s avant l'arrivée : rien n'est jugé ;
  - course coupée au tour 20 : mêmes calculs avant.
- Sans le correctif, le test du tour de décélération échoue : le jugement du plein change.

Instantanés : seulement des renommages (`announced` → `computed`, `said` → `replayed_line`) et le nouveau champ `finish_proven` (vrai pour Monza 20:10, faux pour 21:39). Aucun chiffre n'a changé.

## Second contre-audit et 0.60.2 (19 déc. 2026)

Le directeur produit accepte la contestation sur le chrono. Il signale deux défauts du banc de plein, que j'ai reproduits sur la vraie course de Monza 20:10 **avant** correction (test `real_corpus::fuel_verdict_stops_at_the_flag_and_at_the_next_refuel`).

- **A. Le niveau à l'arrivée lisait les échantillons après le drapeau.** Le minimum de `finish_level` allait jusqu'à la fin du fichier.
  - Reproduction : 60 s de roulage hors stands ajoutées après le drapeau, en consommant 1 %. Le niveau à l'arrivée passe de 2,79 % à 1,79 %, et la marge en suivant l'ingénieur de 0,64 à 0,40 tour.
  - Le verdict ne s'inverse pas ici, mais il suffit d'un peu plus de consommation pour passer sous 0,3. Mon test de tour de décélération de la 0.60.1 ne le voyait pas : il recopiait des niveaux plus hauts que celui de l'arrivée.
  - Correctif : niveau mesuré sur le dernier tour, drapeau compris, rien après. Les arrêts après le drapeau (retour au garage) ne comptent plus.
- **B. Avec deux ravitaillements, le premier arrêt était jugé jusqu'à l'arrivée.** Le second plein était ignoré.
  - Reproduction : second plein fabriqué au tour 30 (+10 %). Le premier arrêt est alors jugé à 3,50 tours de marge au lieu de 0,64, un faux verdict que la règle 0,3–0,8 aurait rejeté.
  - Correctif : chaque relais est mesuré jusqu'au ravitaillement suivant, sinon jusqu'à l'arrivée. L'ingénieur vise l'arrivée : seul un arrêt sans autre plein ensuite est jugé (`evaluable`). Les autres sont mesurés sur leur relais, mais marqués non évaluables, et la règle de plein les ignore.

Effet sur le corpus : aucun chiffre ne change. Sur les deux courses rejouées (Monza 20:10 et 21:39), avec trois temps d'arrêt, j'ai comparé l'ancien et le nouveau code à 6 décimales : niveau à l'arrivée, consommation, besoin et marges sont identiques. Le corpus ne contient qu'un arrêt par course rejouée, et chaque enregistrement s'arrête au drapeau. Les 11 autres séances ne passent pas par ce calcul. Instantanés : seulement le nouveau champ `evaluable` (vrai sur les deux arrêts).

Limite : un arrêt suivi d'un autre plein n'est pas encore jugé, parce que la cible de l'ingénieur pour un relais intermédiaire n'est pas vérifiée. C'est à traiter avec P2 (0.61), sur une course réelle à deux arrêts.
