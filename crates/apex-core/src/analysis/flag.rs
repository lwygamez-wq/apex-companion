//! Fin d'une course au temps : l'arrivée est-elle prouvée par l'enregistrement, et les tours annoncés
//! par l'ingénieur aux derniers passages étaient-ils justes ?
//!
//! Règle de course (rF2 / LMU) : le drapeau tombe au premier passage du **leader général** après la fin
//! du chrono ; chaque pilote finit à son premier passage après ce drapeau. Être doublé ne retire pas de
//! tour, le leader peut en ajouter un.
//!
//! Preuve, avec les seules données enregistrées à chaque passage de la ligne (`LapEvent`, Apex 0.38+) :
//! - la fin du chrono `T0 = et + time_remain_s` (constante, relevée à chaque passage) ;
//! - le passage du leader juste avant le tien : `et − time_behind_leader` quand tu es dans le même tour
//!   que lui (`laps_behind_leader = 0`), ou ton propre passage si tu es en tête (place 1).
//!
//! Ton arrivée est le premier de tes passages dont le passage du leader qui le précède est postérieur à
//! `T0` (le leader avait déjà pris le drapeau). Tout le reste est **non prouvé**, avec la raison :
//! - chrono non enregistré (fichiers d'avant la 0.38) ;
//! - enregistrement arrêté avant un passage prouvé (abandon, fin tronquée, coupure) ;
//! - pilote doublé (le passage du leader ne se déduit pas de l'écart) ;
//! - hors catégorie la plus rapide (le leader général n'est pas dans ta catégorie : son passage n'est
//!   pas mesuré de façon sûre).
//!
//! Une fin de fichier ou un chrono à zéro ne prouvent jamais l'arrivée à eux seuls.

use crate::ingest::lmu::LapEvent;
use serde::Serialize;

/// Arrivée prouvée : le passage où tu as pris le drapeau.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Finish {
    /// Temps de séance du passage d'arrivée (s).
    pub et: f64,
    /// Compteur de tours du jeu à ce passage.
    pub total_laps: i32,
    /// Fin du chrono (s, temps de séance).
    pub chrono_zero_et: f64,
    /// Passage du leader qui a donné le drapeau, estimé à la seconde près (s, temps de séance).
    pub leader_flag_et: f64,
}

/// Arrivée prouvée, ou pourquoi elle ne l'est pas.
/// `last_et` : temps de séance du dernier échantillon enregistré (sépare abandon et fin tronquée).
pub fn prove_finish(events: &[LapEvent], top_class: bool, last_et: f64) -> Result<Finish, String> {
    let zeros: Vec<f64> = events.iter().filter_map(|e| e.time_remain_s.map(|r| e.et + r)).collect();
    if zeros.is_empty() {
        return Err("fin de chrono non enregistrée (course enregistrée avant Apex 0.38, ou course au nombre de tours)".into());
    }
    let mut z = zeros.clone();
    z.sort_by(|a, b| a.total_cmp(b));
    let t0 = z[z.len() / 2];
    if !top_class {
        return Err("hors catégorie la plus rapide : le passage du leader général n'est pas mesuré de façon sûre".into());
    }
    let mut saw_after_zero = false;
    for e in events.iter().filter(|e| e.et >= t0 - 0.5) {
        saw_after_zero = true;
        let leader = if e.place == 1 && e.laps_behind_leader == 0 {
            Some(e.et)
        } else if e.laps_behind_leader == 0 && e.time_behind_leader > 0.0 {
            Some(e.et - e.time_behind_leader)
        } else if e.laps_behind_leader > 0 {
            return Err("pilote doublé à la fin : le passage du leader ne se déduit pas de l'écart enregistré".into());
        } else {
            None
        };
        match leader {
            Some(l) if l >= t0 => return Ok(Finish { et: e.et, total_laps: e.total_laps, chrono_zero_et: t0, leader_flag_et: l }),
            Some(_) => {}
            None => return Err("écart au leader non enregistré après la fin du chrono".into()),
        }
    }
    Err(if saw_after_zero || last_et > t0 {
        "l'enregistrement s'arrête avant un passage prouvé après le drapeau (fin tronquée ou abandon)".into()
    } else {
        "l'enregistrement s'arrête avant la fin du chrono (abandon ou coupure)".into()
    })
}

/// Une annonce de l'ingénieur à un des derniers passages, et la vérité.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FlagCall {
    /// Passages restants avant l'arrivée à ce moment (5 = cinquième avant, 1 = dernier tour commencé).
    pub before_finish: u32,
    /// Compteur de tours du jeu à ce passage.
    pub total_laps: i32,
    /// Temps de chrono restant à ce passage (s, négatif après la fin du chrono).
    pub chrono_left_s: f64,
    /// Tours restants annoncés (tour qui commence compris) ; `None` : l'ingénieur ne donnait plus de chiffre.
    pub announced: Option<u32>,
    /// Tours réellement parcourus jusqu'au drapeau (tour qui commence compris).
    pub actual: u32,
    /// `announced − actual` : négatif = sous-estimation (risque de panne), positif = surestimation.
    pub error: Option<i32>,
    /// Message de stratégie dit à ce passage dans le rejeu, s'il y en a un (calcul rejoué, pas le journal).
    pub said: Option<String>,
}

/// Fin de course vérifiée : arrivée prouvée et les cinq derniers passages, ou raison de l'exclusion.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct FlagReview {
    pub finish: Option<Finish>,
    /// Pourquoi l'arrivée n'est pas prouvée (rien n'est jugé dans ce cas).
    pub excluded: Option<String>,
    pub calls: Vec<FlagCall>,
    pub exact: u32,
    pub under: u32,
    pub over: u32,
    /// Passages où l'ingénieur ne donnait plus de chiffre.
    pub silent: u32,
}

/// Juge les annonces faites à tes passages de ligne (`(temps de séance, tours annoncés, message dit)`,
/// dans l'ordre) contre l'arrivée prouvée. Seuls les 5 derniers passages avant l'arrivée sont gardés.
pub fn review(events: &[LapEvent], announced: &[(f64, Option<u32>, Option<String>)], top_class: bool, last_et: f64) -> FlagReview {
    let finish = match prove_finish(events, top_class, last_et) {
        Ok(f) => f,
        Err(e) => return FlagReview { excluded: Some(e), ..Default::default() },
    };
    // Tes passages, de l'enregistrement, jusqu'à l'arrivée comprise.
    let crossings: Vec<&LapEvent> = events.iter().filter(|e| e.et <= finish.et + 0.01).collect();
    let n = crossings.len();
    let mut out = FlagReview { finish: Some(finish), ..Default::default() };
    for (k, e) in crossings.iter().enumerate().take(n.saturating_sub(1)).skip(n.saturating_sub(6)) {
        let actual = (n - 1 - k) as u32;
        // L'annonce relevée au même passage (à 2 s près : le coach voit la ligne un échantillon après).
        let hit = announced.iter().find(|(t, _, _)| (t - e.et).abs() < 2.0);
        let a = hit.and_then(|(_, a, _)| *a);
        let said = hit.and_then(|(_, _, m)| m.clone());
        let error = a.map(|a| a as i32 - actual as i32);
        match error {
            Some(0) => out.exact += 1,
            Some(x) if x < 0 => out.under += 1,
            Some(_) => out.over += 1,
            None => out.silent += 1,
        }
        out.calls.push(FlagCall { before_finish: actual, total_laps: e.total_laps, chrono_left_s: finish.chrono_zero_et - e.et, announced: a, actual, error, said });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un passage : temps de séance, chrono restant, place, tours et secondes de retard sur le leader.
    fn ev(et: f64, remain: Option<f64>, place: u8, lb: i32, tb: f64, laps: i32) -> LapEvent {
        LapEvent { et, total_laps: laps, lap_time: 100.0, s1: 0.0, s2: 0.0, place, laps_behind_leader: lb, time_behind_leader: tb, time_remain_s: remain, class_median_s: None, class_best_s: None, class_cars: 0 }
    }

    /// Tours de 100 s, chrono à zéro à 1 000 s ; tu passes à 900, 1 000 (+0,5), 1 100… ; le leader
    /// passe 20 s avant toi.
    fn race(gap: f64, cross: &[f64]) -> Vec<LapEvent> {
        cross.iter().enumerate().map(|(i, &t)| ev(t, Some(1000.0 - t), 3, 0, gap, 9 + i as i32)).collect()
    }

    #[test]
    fn leader_one_second_after_zero_gives_the_flag_at_your_next_crossing() {
        // Leader 1 s après zéro (passage à 1 001), toi à 1 021 : tu finis là, 0 tour de plus.
        let f = prove_finish(&race(20.0, &[921.0, 1021.0, 1121.0]), true, 0.0).unwrap();
        assert_eq!(f.et, 1021.0);
        assert!((f.leader_flag_et - 1001.0).abs() < 1e-9);
    }

    #[test]
    fn leader_one_second_before_zero_adds_a_lap() {
        // Leader 1 s avant zéro (999) : il repart pour un tour, drapeau à 1 099 ; tu passes à 1 019 sans
        // drapeau et finis à 1 119.
        let f = prove_finish(&race(20.0, &[919.0, 1019.0, 1119.0]), true, 0.0).unwrap();
        assert_eq!(f.et, 1119.0);
        let r = review(&race(20.0, &[719.0, 819.0, 919.0, 1019.0, 1119.0]), &[(719.0, Some(4), None), (819.0, Some(3), None), (919.0, Some(1), None), (1019.0, None, None)], true, 1119.0);
        assert_eq!(r.calls.iter().map(|c| (c.actual, c.error)).collect::<Vec<_>>(), vec![(4, Some(0)), (3, Some(0)), (2, Some(-1)), (1, None)]);
        assert_eq!((r.exact, r.under, r.over, r.silent), (2, 1, 0, 1));
    }

    #[test]
    fn leader_yourself_finishes_at_your_first_crossing_after_zero() {
        let e = vec![ev(950.0, Some(50.0), 1, 0, 0.0, 10), ev(1050.0, Some(-50.0), 1, 0, 0.0, 11), ev(1150.0, Some(-150.0), 1, 0, 0.0, 12)];
        assert_eq!(prove_finish(&e, true, 0.0).unwrap().et, 1050.0);
    }

    #[test]
    fn lapped_truncated_abandon_and_old_files_are_never_judged() {
        // Doublé : le passage du leader ne se déduit pas.
        let mut e = race(20.0, &[919.0, 1019.0]);
        e[1].laps_behind_leader = 1;
        assert!(prove_finish(&e, true, 0.0).unwrap_err().contains("doublé"));
        // Fin tronquée : dernier passage enregistré avant le drapeau du leader (il passe à 999).
        assert!(prove_finish(&race(20.0, &[919.0, 1019.0]), true, 0.0).unwrap_err().contains("fin tronquée"));
        // Passages relevés jusqu'à 819 seulement, mais échantillons jusqu'à 1 050 : fin tronquée, pas abandon.
        assert!(prove_finish(&race(20.0, &[719.0, 819.0]), true, 1050.0).unwrap_err().contains("fin tronquée"));
        // Abandon avant la fin du chrono.
        assert!(prove_finish(&race(20.0, &[719.0, 819.0]), true, 0.0).unwrap_err().contains("avant la fin du chrono"));
        // Fichier d'avant 0.38 : pas de chrono.
        let old: Vec<LapEvent> = (0..5).map(|i| ev(100.0 * i as f64, None, 3, 0, 0.0, i)).collect();
        assert!(prove_finish(&old, true, 0.0).unwrap_err().contains("0.38"));
        // Hors catégorie la plus rapide.
        assert!(prove_finish(&race(20.0, &[921.0, 1021.0]), false, 0.0).unwrap_err().contains("catégorie"));
        // Rien n'est jugé quand l'arrivée n'est pas prouvée.
        let r = review(&race(20.0, &[919.0, 1019.0]), &[(919.0, Some(1), None)], true, 1019.0);
        assert!(r.excluded.is_some() && r.calls.is_empty());
    }
}
