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
