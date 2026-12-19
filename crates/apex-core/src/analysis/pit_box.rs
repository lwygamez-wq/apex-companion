//! Position du ravitaillement par rapport à la ligne (0.61, directive P2).
//!
//! Aux passages de ligne, l'ingénieur compte en tours entiers : « box à la fin du tour X », puis
//! `n − b` tours après l'arrêt. Selon le circuit et le box, la voiture s'arrête juste avant la ligne
//! (Imola, 0,95 à 0,97 du tour) ou juste après, la ligne étant dans la voie (Monza 0,005 à 0,011,
//! Bahreïn 0,028). Connaître ce côté et cette position rend la consigne de ligne égale, à données
//! constantes, à celle de l'entrée des stands (distance exacte depuis l'arrêt).
//!
//! Règles (contre-audit 0.60.2) :
//! - une observation = un arrêt avec ravitaillement, voiture immobile dans la voie ; une simple
//!   traversée (drive-through, stand sans plein) n'apprend rien ;
//! - une course compte une fois (clé : son heure de départ), même importée ou rejouée deux fois ;
//! - seules les courses antérieures comptent (aucune séance future n'aide à prédire un arrêt passé) ;
//! - même circuit, même longueur de tour (à 0,5 % près) ;
//! - appris seulement si les deux dernières courses concordent (même côté, positions à 0,03 tour
//!   près) ; sinon, ou avec moins de deux courses, la consigne de ligne reste provisoire.

use crate::ingest::lmu::{unwrapped_distance, Recording};
use serde::Serialize;

/// Écart toléré entre deux positions d'arrêt (fraction de tour) pour parler du même box : un box
/// voisin est à quelques mètres, un box de l'autre côté de la ligne change de côté.
pub const SAME_BOX: f32 = 0.03;

/// Un ravitaillement observé dans une course.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BoxObservation {
    /// Heure de départ de la course (clé : une course ne compte qu'une fois).
    pub session_unix: i64,
    pub track: String,
    pub track_len_m: f32,
    /// Position de la voiture immobile au ravitaillement, en fraction du tour (0 = ligne).
    pub pos: f32,
    /// La ligne a été franchie dans la voie avant le ravitaillement (box après la ligne).
    pub after_line: bool,
}

/// Position du box retenue pour la consigne de ligne.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BoxPos {
    pub pos: f32,
    pub after_line: bool,
}

impl BoxPos {
    /// Tours de course après l'arrêt, quand la ligne annonce « box à la fin du tour » avec `whole`
    /// tours entiers ensuite : moins la part du tour déjà faite au box (après la ligne), ou plus le
    /// bout de tour qui reste jusqu'à la ligne (avant la ligne).
    pub fn laps_after(&self, whole: f32) -> f32 {
        if self.after_line {
            whole - self.pos
        } else {
            whole + (1.0 - self.pos)
        }
    }

    /// Distance (tours) de la voiture au box, depuis la position `pct` du tour en cours (entrée des
    /// stands, avant la ligne). 0 si la voiture est déjà au-delà.
    pub fn to_box(&self, pct: f32) -> f32 {
        let d = if self.after_line { (1.0 - pct) + self.pos } else { self.pos - pct };
        d.clamp(0.0, 1.0)
    }

    pub fn concordant(&self, o: &BoxPos) -> bool {
        self.after_line == o.after_line && (self.pos - o.pos).abs() <= SAME_BOX
    }
}

/// Ce que l'ingénieur sait du box pour cette course.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BoxKnowledge {
    /// Position apprise (deux courses antérieures concordantes), sinon `None` : consigne provisoire.
    pub learned: Option<BoxPos>,
    /// Courses antérieures admissibles (une par course, même circuit et même tour).
    pub sessions: usize,
    /// Pourquoi la position n'est pas apprise.
    pub reason: Option<String>,
}

impl Default for BoxKnowledge {
    fn default() -> Self {
        Self { learned: None, sessions: 0, reason: Some("aucune course antérieure sur ce circuit".into()) }
    }
}

/// Ravitaillements d'un enregistrement LMU (avant le drapeau ou non : un retour au garage ne remet
/// pas d'énergie à l'arrêt dans la voie, il ne passe pas les filtres).
pub fn observe(r: &Recording) -> Vec<BoxObservation> {
    let t = &r.ticks;
    let len = r.header.track_length_m as f64;
    if t.len() < 2 || len <= 100.0 {
        return vec![];
    }
    let dist = unwrapped_distance(t, &r.anchors, len);
    let energy = t.iter().any(|k| k.energy > 0.0);
    let level = |k: &crate::ingest::lmu::Tick| if energy { k.energy } else { k.fuel };
    let first_lap = t[0].lap;
    let mut out = vec![];
    let mut i = 1;
    while i < t.len() {
        if !(t[i].pit && !t[i - 1].pit) {
            i += 1;
            continue;
        }
        let entry = i;
        let mut j = i;
        while j < t.len() && t[j].pit {
            j += 1;
        }
        // Sortie des stands au départ : pas un arrêt de course.
        if t[entry].lap > first_lap {
            if let Some(b) = visit_box(t, &dist, len, entry, j, &level) {
                out.push(BoxObservation { session_unix: r.header.started_at_unix, track: r.header.track.clone(), track_len_m: r.header.track_length_m, pos: b.pos, after_line: b.after_line });
            }
        }
        i = j.max(i + 1);
    }
    out
}

/// Box d'une visite de la voie (échantillons `entry..exit`, `exit` = premier hors de la voie) : position
/// médiane de la voiture immobile, si le niveau a remonté de plus de 2 (ravitaillement). Une traversée
/// sans arrêt ni plein n'en a pas. Côté et position doivent se confirmer (ligne franchie dans la voie →
/// début de tour, sinon fin de tour), sinon rien.
pub fn visit_box(t: &[crate::ingest::lmu::Tick], dist: &[f64], len: f64, entry: usize, exit: usize, level: &dyn Fn(&crate::ingest::lmu::Tick) -> f32) -> Option<BoxPos> {
    let exit = exit.min(t.len());
    let still: Vec<usize> = (entry..exit).filter(|&k| t[k].speed < 0.5).collect();
    let refuel = t.get(exit).map(level).unwrap_or(0.0) > level(&t[entry]) + 2.0;
    if !refuel || still.is_empty() {
        return None;
    }
    let mut pcts: Vec<f32> = still.iter().map(|&k| (dist[k].rem_euclid(len) / len) as f32).collect();
    pcts.sort_by(f32::total_cmp);
    let pos = pcts[pcts.len() / 2];
    let after_line = t[still[still.len() / 2]].lap != t[entry].lap;
    (after_line == (pos < 0.5)).then_some(BoxPos { pos, after_line })
}

/// Position du box pour une course sur `track` (tour de `track_len_m`) qui démarre à `before_unix`,
/// d'après les observations des courses antérieures (`before_unix` ≤ 0 : toutes, cas du direct où la
/// course en cours n'est pas encore en base).
pub fn learn(obs: &[BoxObservation], track: &str, track_len_m: f32, before_unix: i64) -> BoxKnowledge {
    let mut per: Vec<(i64, Vec<&BoxObservation>)> = vec![];
    for o in obs.iter().filter(|o| o.track == track && (o.track_len_m - track_len_m).abs() <= track_len_m * 0.005 && (before_unix <= 0 || o.session_unix < before_unix)) {
        match per.iter_mut().find(|(s, _)| *s == o.session_unix) {
            Some((_, v)) => {
                // La même course relue (import en double) : même arrêt, compté une fois.
                if !v.iter().any(|x| x.pos == o.pos && x.after_line == o.after_line) {
                    v.push(o);
                }
            }
            None => per.push((o.session_unix, vec![o])),
        }
    }
    per.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
    // Une position par course : ses arrêts doivent concorder entre eux.
    let mut sessions: Vec<BoxPos> = vec![];
    for (_, v) in &per {
        let a = BoxPos { pos: v[0].pos, after_line: v[0].after_line };
        if v.iter().all(|o| a.concordant(&BoxPos { pos: o.pos, after_line: o.after_line })) {
            let mut p: Vec<f32> = v.iter().map(|o| o.pos).collect();
            p.sort_by(f32::total_cmp);
            sessions.push(BoxPos { pos: p[p.len() / 2], after_line: a.after_line });
        } else {
            return BoxKnowledge { learned: None, sessions: per.len(), reason: Some("arrêts à deux box différents dans une même course".into()) };
        }
    }
    let n = sessions.len();
    match sessions.as_slice() {
        [a, b, ..] if a.concordant(b) => BoxKnowledge { learned: Some(BoxPos { pos: (a.pos + b.pos) / 2.0, after_line: a.after_line }), sessions: n, reason: None },
        [_, _, ..] => BoxKnowledge { learned: None, sessions: n, reason: Some("box différent entre tes deux dernières courses ici".into()) },
        _ => BoxKnowledge { learned: None, sessions: n, reason: Some(format!("{n} course antérieure avec arrêt sur ce circuit, il en faut 2")) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn o(s: i64, pos: f32, after: bool) -> BoxObservation {
        BoxObservation { session_unix: s, track: "Monza".into(), track_len_m: 5793.0, pos, after_line: after }
    }

    #[test]
    fn learns_only_from_two_distinct_concordant_earlier_races() {
        // Une course : provisoire.
        let k = learn(&[o(100, 0.006, true)], "Monza", 5793.0, 0);
        assert_eq!((k.learned, k.sessions), (None, 1));
        assert_eq!(k.reason.as_deref(), Some("1 course antérieure avec arrêt sur ce circuit, il en faut 2"));
        // La même course importée deux fois : toujours une.
        let k = learn(&[o(100, 0.006, true), o(100, 0.006, true)], "Monza", 5793.0, 0);
        assert_eq!((k.learned, k.sessions), (None, 1));
        // Deux courses concordantes : appris (moyenne).
        let k = learn(&[o(100, 0.006, true), o(200, 0.010, true)], "Monza", 5793.0, 0);
        let b = k.learned.unwrap();
        assert!(b.after_line && (b.pos - 0.008).abs() < 1e-6, "{b:?}");
        // Une course future n'aide pas à prédire un arrêt passé.
        let k = learn(&[o(100, 0.006, true), o(200, 0.010, true)], "Monza", 5793.0, 150);
        assert_eq!((k.learned, k.sessions), (None, 1));
        // Autre circuit ou autre tracé (longueur) : pas compatibles.
        assert_eq!(learn(&[o(100, 0.006, true), o(200, 0.010, true)], "Imola", 5793.0, 0).sessions, 0);
        assert_eq!(learn(&[o(100, 0.006, true), o(200, 0.010, true)], "Monza", 5000.0, 0).sessions, 0);
    }

    #[test]
    fn a_box_change_or_a_conflict_keeps_the_estimate_provisional() {
        // Changement de côté entre les deux dernières courses.
        let k = learn(&[o(100, 0.006, true), o(200, 0.96, false)], "Monza", 5793.0, 0);
        assert_eq!(k.learned, None);
        assert_eq!(k.reason.as_deref(), Some("box différent entre tes deux dernières courses ici"));
        // Même côté mais box éloigné de plus de 0,03 tour.
        assert_eq!(learn(&[o(100, 0.006, true), o(200, 0.05, true)], "Monza", 5793.0, 0).learned, None);
        // Ancien box différent, les deux dernières courses concordent : appris.
        let k = learn(&[o(50, 0.96, false), o(100, 0.006, true), o(200, 0.010, true)], "Monza", 5793.0, 0);
        assert!(k.learned.is_some() && k.sessions == 3);
        // Deux box dans la même course : conflit.
        let k = learn(&[o(100, 0.006, true), o(100, 0.96, false), o(200, 0.010, true)], "Monza", 5793.0, 0);
        assert_eq!(k.learned, None);
    }

    /// Une visite de la voie : roule jusqu'à 0,99 du tour, s'arrête (avant ou après la ligne), sort.
    fn visit(stop_pct: f64, refuel: bool, stop: bool) -> (Vec<crate::ingest::lmu::Tick>, Vec<f64>) {
        let len = 5000.0;
        let mut t = vec![];
        let mut d = vec![];
        let mut put = |x: f64, speed: f32, pit: bool, e: f32| {
            t.push(crate::ingest::lmu::Tick { lap: if x >= len { 21 } else { 20 }, speed, pit, energy: e, ..Default::default() });
            d.push(x);
        };
        put(4800.0, 60.0, false, 5.0);
        put(4900.0, 20.0, true, 5.0);
        let at = if stop_pct < 0.5 { len + stop_pct * len } else { stop_pct * len };
        for k in 0..5 {
            put(at, if stop { 0.0 } else { 20.0 }, true, if refuel { 5.0 + 12.0 * k as f32 } else { 5.0 });
        }
        put(len + 300.0, 20.0, true, if refuel { 60.0 } else { 5.0 });
        put(len + 400.0, 60.0, false, if refuel { 60.0 } else { 5.0 });
        (t, d)
    }

    #[test]
    fn a_pit_lane_transit_teaches_nothing() {
        let lv = |k: &crate::ingest::lmu::Tick| k.energy;
        // Arrêt après la ligne (ligne franchie dans la voie) et avant la ligne.
        let (t, d) = visit(0.01, true, true);
        assert_eq!(visit_box(&t, &d, 5000.0, 1, 8, &lv), Some(BoxPos { pos: 0.01, after_line: true }));
        let (t, d) = visit(0.995, true, true);
        let b = visit_box(&t, &d, 5000.0, 1, 8, &lv).unwrap();
        assert!(!b.after_line && (b.pos - 0.995).abs() < 1e-6);
        // Traversée sans s'arrêter, ou arrêt sans plein (pénalité) : rien.
        let (t, d) = visit(0.01, false, false);
        assert_eq!(visit_box(&t, &d, 5000.0, 1, 8, &lv), None);
        let (t, d) = visit(0.01, false, true);
        assert_eq!(visit_box(&t, &d, 5000.0, 1, 8, &lv), None);
    }

    #[test]
    fn laps_after_the_stop_on_both_sides_of_the_line() {
        // Box après la ligne (Monza) : « 14 tours après l'arrêt » = 14 − 0,008.
        let a = BoxPos { pos: 0.008, after_line: true };
        assert!((a.laps_after(14.0) - 13.992).abs() < 1e-5);
        // Entrée à 0,97 du tour : 0,03 jusqu'à la ligne + 0,008 au box.
        assert!((a.to_box(0.97) - 0.038).abs() < 1e-5);
        // Box avant la ligne (Imola) : 14 tours + le bout de tour du box à la ligne.
        let b = BoxPos { pos: 0.96, after_line: false };
        assert!((b.laps_after(14.0) - 14.04).abs() < 1e-5);
        assert!((b.to_box(0.90) - 0.06).abs() < 1e-5);
        assert_eq!(b.to_box(0.97), 0.0);
    }
}
