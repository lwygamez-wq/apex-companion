//! Ingénieur de course : suit la stratégie carburant / énergie pendant la course et la dit à la radio.
//!
//! À chaque passage de ligne, avec le niveau réel et ta consommation des derniers tours, il recalcule
//! le plan avec le même moteur que le calculateur (`strategy::target`) : nombre d'arrêts, cible par
//! tour, tour de l'arrêt, niveau à régler au stand. Il ne parle que quand c'est utile :
//! - début de relais : relais n sur m, tour de l'arrêt, cible ;
//! - changement de consigne : lift and coast, dans la cible, ou de la marge pour attaquer ;
//! - rappel du lift tous les 3 tours tant qu'il le faut ;
//! - appel aux stands deux tours avant, puis au tour de l'arrêt avec les réglages (énergie, ratio) ;
//! - carburant qui lâcherait avant l'énergie (ratio trop bas) ;
//! - changement de plan (un arrêt de plus ou de moins), avec hystérésis pour ne pas osciller.

use crate::analysis::strategy::{pit_fill, stops_needed, target, Unit, SAVE_MAX};
use serde::{Deserialize, Serialize};

/// Façon de choisir le nombre d'arrêts en course.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineerMode {
    /// Un arrêt de moins si l'économie demandée reste légère (≤ 4 %).
    #[default]
    Auto,
    /// Le moins d'arrêts possible sans économiser : on attaque.
    Attack,
    /// Un arrêt de moins tant que l'économie reste tenable (≤ 8 %).
    Save,
}

impl EngineerMode {
    /// Économie acceptée pour éviter un arrêt (part de la consommation).
    pub fn tolerance(self) -> f32 {
        match self {
            EngineerMode::Attack => 0.0,
            EngineerMode::Auto => 0.04,
            EngineerMode::Save => SAVE_MAX,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            EngineerMode::Auto => "plan auto",
            EngineerMode::Attack => "plan attaque",
            EngineerMode::Save => "plan économie",
        }
    }
}

/// Plan suivi en course pour un circuit et une voiture (choisi dans le calculateur).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineerPlan {
    pub mode: EngineerMode,
    /// Marge gardée en arrivant au stand et à l'arrivée, en tours de consommation.
    pub margin_laps: f32,
}

impl Default for EngineerPlan {
    fn default() -> Self {
        Self { mode: EngineerMode::Auto, margin_laps: 0.5 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Consommation au-dessus de la cible : lever le pied avant les freinages.
    Lift,
    OnTarget,
    /// Nettement sous la cible : de la marge pour attaquer.
    Push,
}

/// La course vue par l'ingénieur, au passage de la ligne.
#[derive(Debug, Clone, Copy)]
pub struct RaceState {
    pub unit: Unit,
    /// Niveau utile : énergie, ou son équivalent en carburant à bord s'il lâche avant.
    pub level: f32,
    /// Niveau après un arrêt : 100 % (moins si le réservoir de carburant limite), ou le plein en litres.
    pub cap: f32,
    /// Consommation moyenne récente.
    pub per_lap: f32,
    /// Tours à couvrir, celui qui commence compris.
    pub laps_left: u32,
    /// Tour qui vient de se terminer.
    pub lap: i32,
    /// Énergie : ratio carburant conseillé (l par 1 %).
    pub fuel_ratio: Option<f32>,
    /// Énergie : tours possibles avec le carburant à bord et avec l'énergie.
    pub fuel_laps: Option<f32>,
    pub energy_laps: Option<f32>,
    /// MFD du jeu (LMU) : énergie réglée pour le prochain arrêt (%) et tours que le jeu annonce pour ce niveau.
    pub mfd_energy: Option<f32>,
    pub mfd_laps: Option<f32>,
    /// Voiture dans la voie des stands.
    pub in_pits: bool,
    /// Distance de course restante en tours, fraction du tour en cours comprise (course au temps : fin du
    /// chrono et passage du leader pris en compte). Exacte à l'entrée des stands, où que soit la ligne.
    pub laps_exact: Option<f32>,
    /// Consommation retenue pour le plein : la plus haute de la moyenne récente et de la médiane des tours
    /// de course (≥ 5 tours). Rejeu des 2 courses de Monza du 18 nov. : la moyenne des 3 derniers tours
    /// avant l'arrêt (4,32 et 4,27 %) sous-estimait la fin de course (4,37 et 4,40 %, poussée des derniers
    /// tours) ; avec la médiane (4,36 et 4,30 %), l'arrivée tombe à 0,64 et 0,39 tour.
    pub per_lap_fill: Option<f32>,
    /// Course au temps sans temps d'arrêt connu (ni sur ce circuit, ni ailleurs) : le chrono restant ne
    /// retire pas le temps passé au stand, ce qui compte un tour de trop (rejeu Monza 18 nov. : +4,3 %).
    pub pit_time_unknown: bool,
    /// Position dans le tour en cours (0 = ligne) : distance de l'entrée des stands au box.
    pub lap_pct: f32,
}

/// Dernière consigne calculée (écran « Au volant », commande « stratégie »).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct EngineerCall {
    pub mode: EngineerMode,
    pub stops_left: u32,
    /// Relais en cours et nombre de relais de la course (arrêts faits + restants + 1).
    pub stint: u32,
    pub stints: u32,
    pub target_per_lap: f32,
    pub per_lap: f32,
    pub verdict: Verdict,
    /// Dernier tour du relais (arrêt à la fin de ce tour), et tours d'ici là (celui qui commence compris).
    pub box_lap: Option<i32>,
    pub laps_to_box: Option<u32>,
    /// Au prochain arrêt : niveau à régler et, en énergie, carburant que met le ratio.
    pub fill: Option<f32>,
    pub fill_fuel_l: Option<f32>,
    pub fuel_ratio: Option<f32>,
    /// Le carburant lâchera avant l'énergie : ratio trop bas au dernier arrêt.
    pub fuel_limits: bool,
    /// Tours de marge à l'arrivée au rythme actuel (dernier relais).
    pub finish_spare_laps: Option<f32>,
    /// Tours restant à couvrir.
    pub laps_left: u32,
    /// MFD du jeu : énergie réglée (%), et tours que le jeu compte avec le niveau conseillé.
    pub mfd_energy: Option<f32>,
    pub game_laps_for_fill: Option<f32>,
    /// Tours à couvrir après le prochain arrêt.
    pub laps_after_stop: Option<u32>,
    /// Base du niveau à régler : tours de course après l'arrêt (fraction comprise) et consommation
    /// retenue (0.61). Dernier arrêt : mêmes règles qu'à l'entrée des stands.
    pub fill_laps: Option<f32>,
    pub fill_per: Option<f32>,
    /// Niveau provisoire : vrai à chaque passage de ligne, box appris ou non (0.61.1 : les tours restants
    /// peuvent encore changer d'un tour) ; le chiffre définitif est donné à l'entrée des stands.
    pub fill_provisional: bool,
    /// À l'entrée des stands : niveau dit avant (arrondi) quand le chiffre ou le ratio a changé (« Correction »).
    #[serde(default)]
    pub fill_corrected_from: Option<f32>,
}

#[derive(Debug, Default)]
pub struct Engineer {
    plan: EngineerPlan,
    stops_done: u32,
    stops_left: Option<u32>,
    /// Ravitaillement : plus bas niveau depuis la dernière reprise de consommation, niveau précédent.
    low: f64,
    prev: f64,
    filling: bool,
    stint_announced: bool,
    last_verdict: Option<Verdict>,
    last_lift_lap: i32,
    box_calls: u8,
    /// Tour de l'arrêt annoncé (« box au prochain tour ») : figé, sauf s'il devient inatteignable.
    committed_box: Option<i32>,
    fuel_warned: bool,
    last: Option<EngineerCall>,
    /// Consigne déjà donnée à l'entrée des stands pour l'arrêt en cours.
    pit_entry_done: bool,
    /// Niveau dit au dernier « box » (arrondi) : redit s'il change quand le pilote reste en piste.
    said_fill: Option<f32>,
    /// Ratio dit avec ce niveau (deux décimales), s'il a été dit.
    said_ratio: Option<f32>,
    /// Position du box apprise sur tes courses précédentes ici (`analysis::pit_box`), et pourquoi elle
    /// ne l'est pas.
    box_pos: Option<crate::analysis::pit_box::BoxPos>,
    box_reason: Option<String>,
}

/// Le MFD du jeu face au niveau conseillé : bon, trop haut ou trop bas (le cas qui fait tomber en panne).
fn mfd_say(fill: f32, m: f32) -> String {
    let f = up(fill);
    if (m - f).abs() < 1.5 {
        " Ton MFD est déjà bon.".to_string()
    } else if m > f {
        format!(" Ton MFD est à {m:.0} %, {:.0} de trop : baisse à {f:.0}.", m - f)
    } else {
        format!(" Ton MFD est à {m:.0} %, il manque {:.0} : monte à {f:.0}, sinon panne avant l'arrivée.", f - m)
    }
}

/// « 4,82 % », « 0,15 % », « 2,35 litres » : deux décimales, l'écart à la cible se joue au centième.
fn per(unit: Unit, v: f32) -> String {
    let n = format!("{v:.2}").replace('.', ",");
    match unit {
        Unit::Energy => format!("{n} %"),
        Unit::Litres => format!("{n} litre{}", if v >= 2.0 { "s" } else { "" }),
    }
}

/// Niveau à régler, arrondi au-dessus (sans que le bruit du calcul ajoute 1 : 100,000 01 → 100).
fn up(v: f32) -> f32 {
    (v - 0.05).ceil()
}

fn plural(n: u32, w: &str) -> String {
    format!("{n} {w}{}", if n > 1 { "s" } else { "" })
}

impl Engineer {
    pub fn new(plan: EngineerPlan) -> Self {
        Self { plan, low: f64::MAX, ..Default::default() }
    }

    pub fn plan(&self) -> EngineerPlan {
        self.plan
    }

    /// Nouveau plan choisi (calculateur) : le nombre d'arrêts est recalculé au prochain tour.
    pub fn set_plan(&mut self, plan: EngineerPlan) {
        if plan != self.plan {
            self.plan = plan;
            self.stops_left = None;
        }
    }

    /// Nouvelle séance : on repart de zéro (le plan choisi reste, la position du box aussi).
    pub fn reset(&mut self) {
        let (b, why) = (self.box_pos, self.box_reason.clone());
        *self = Self::new(self.plan);
        self.box_pos = b;
        self.box_reason = why;
    }

    /// Position du box apprise sur les courses précédentes (`analysis::pit_box::learn`).
    pub fn set_box(&mut self, k: &crate::analysis::pit_box::BoxKnowledge) {
        self.box_pos = k.learned;
        self.box_reason = k.reason.clone();
    }

    pub fn box_pos(&self) -> Option<crate::analysis::pit_box::BoxPos> {
        self.box_pos
    }

    /// Ravitaillement vu dans cette course : un box différent de celui appris (changement de box)
    /// rend la consigne de ligne provisoire pour la suite de la course.
    pub fn box_seen(&mut self, b: crate::analysis::pit_box::BoxPos) {
        if self.box_pos.is_some_and(|p| !p.concordant(&b)) {
            self.box_pos = None;
            self.box_reason = Some("box différent de tes courses précédentes ici".into());
        }
    }

    /// Sortie de la voie des stands. Sans ravitaillement (simple traversée, pénalité), l'arrêt prévu
    /// reste à faire : sa consigne d'entrée sera redonnée à la prochaine entrée.
    pub fn on_pit_exit(&mut self) {
        self.pit_entry_done = false;
    }

    pub fn last(&self) -> Option<&EngineerCall> {
        self.last.as_ref()
    }

    /// Arrêts encore prévus (connu après le premier tour de course).
    pub fn stops_left(&self) -> Option<u32> {
        self.stops_left
    }

    pub fn stops_done(&self) -> u32 {
        self.stops_done
    }

    /// Échantillon : un niveau qui remonte de plus de 2 (% ou l) est un ravitaillement.
    pub fn observe(&mut self, level: f64) {
        if level <= 0.0 {
            return;
        }
        if self.filling {
            if level < self.prev - 1e-4 {
                self.filling = false;
                self.low = level;
            }
        } else {
            self.low = self.low.min(level);
            if level > self.low + 2.0 {
                self.filling = true;
                self.stops_done += 1;
                self.pit_entry_done = false;
                self.stops_left = self.stops_left.map(|s| s.saturating_sub(1));
                self.stint_announced = false;
                self.box_calls = 0;
                self.committed_box = None;
                self.fuel_warned = false;
                self.said_fill = None;
                self.said_ratio = None;
            }
        }
        self.prev = level;
    }

    /// Entrée dans la voie des stands avec un arrêt prévu : niveau à régler calculé sur la distance de course
    /// exacte qui reste depuis l'arrêt (fraction du tour en cours comprise). Les annonces aux passages de
    /// ligne comptent en tours entiers ; selon que l'arrêt est avant ou après la ligne, elles peuvent avoir
    /// un tour de moins (Monza, 18 nov. : 54 % annoncés pour 58 % nécessaires).
    pub fn on_pit_entry(&mut self, s: &RaceState) -> Option<String> {
        let r = self.stops_left.filter(|r| *r > 0)?;
        let x = s.laps_exact.filter(|x| *x > 0.0)?;
        if self.pit_entry_done || s.per_lap <= 0.0 || s.cap <= 0.0 {
            return None;
        }
        self.pit_entry_done = true;
        // Distance de course depuis le box, pas depuis l'entrée de la voie, si sa position est apprise :
        // même base que la consigne de ligne (0.61).
        let x = x - self.box_pos.map(|b| b.to_box(s.lap_pct)).unwrap_or(0.0);
        let per = s.per_lap_fill.filter(|p| *p > 0.0).unwrap_or(s.per_lap).max(s.per_lap);
        let reserve = self.plan.margin_laps.max(0.0) * per;
        // Relais restants équilibrés, comme `pit_fill`, mais sur la distance exacte.
        let fill = (x / r as f32 * per + reserve).min(s.cap);
        let u = s.unit;
        let ratio = s.fuel_ratio.filter(|_| u == Unit::Energy);
        let fill_fuel_l = ratio.map(|rt| fill * rt);
        let mfd_energy = s.mfd_energy.filter(|_| u == Unit::Energy);
        let game_laps_for_fill = match (mfd_energy, s.mfd_laps) {
            (Some(m), Some(l)) if m >= 5.0 && l > 0.0 => Some(l * up(fill) / m),
            _ => None,
        };
        let need = (x / r as f32 - 0.05).ceil().max(0.0) as u32;
        // Réglage déjà dit avant l'entrée (0.61.1) : même niveau et même ratio, on le confirme ; sinon le
        // pilote a peut-être déjà réglé l'ancien chiffre, on dit « correction ». Rien dit avant : la cible seule.
        let r2 = |v: f32| (v * 100.0).round() / 100.0;
        let ratio_changed = matches!((self.said_ratio, ratio), (Some(a), Some(b)) if a != r2(b));
        let corrected_from = self.said_fill.filter(|f| *f != up(fill) || ratio_changed);
        let (head, same) = match (self.said_fill, corrected_from) {
            (Some(_), None) => ("Dans la voie : ", ", comme annoncé"),
            (Some(_), Some(_)) => ("Dans la voie, correction : ", ""),
            (None, _) => ("Dans la voie : ", ""),
        };
        let set = match (u, fill_fuel_l, ratio) {
            (Unit::Energy, Some(l), Some(rt)) => format!("{head}règle l'énergie à {:.0} %{same}, ratio {}, soit {:.0} litres.", up(fill), format!("{rt:.2}").replace('.', ","), l.round()),
            (Unit::Energy, _, _) => format!("{head}règle l'énergie à {:.0} %{same}.", up(fill)),
            (Unit::Litres, _, _) => format!("{head}mets {:.0} litres{same}.", up(fill)),
        };
        let mfd = mfd_energy.map(|m| mfd_say(fill, m)).unwrap_or_default();
        let game = match game_laps_for_fill {
            Some(g) if g + 0.5 < x / r as f32 => format!(" Attention, le jeu ne compte que {} avec ce niveau, il en faut {need}.", plural((g + 1e-3).floor() as u32, "tour")),
            _ => String::new(),
        };
        let unknown = if s.pit_time_unknown { " Temps d'arrêt inconnu sur ce circuit : niveau calculé sans le temps au stand, il peut compter un tour de trop." } else { "" };
        if let Some(c) = self.last.as_mut() {
            c.fill = Some(fill);
            c.fill_fuel_l = fill_fuel_l;
            c.laps_after_stop = Some(need);
            c.fill_laps = Some(x / r as f32);
            c.fill_per = Some(per);
            c.fill_provisional = false;
            c.fill_corrected_from = corrected_from;
            c.mfd_energy = mfd_energy;
            c.game_laps_for_fill = game_laps_for_fill;
            c.laps_to_box = Some(1);
        }
        self.box_calls = 2;
        self.said_fill = Some(up(fill));
        self.said_ratio = ratio.map(r2);
        Some(format!("{set}{mfd}{game}{unknown}"))
    }

    /// Passage de la ligne en course : met à jour la consigne et renvoie le message radio s'il y a lieu.
    pub fn on_lap(&mut self, s: &RaceState) -> Option<String> {
        if s.laps_left == 0 || s.per_lap <= 0.0 || s.cap <= 0.0 {
            return None;
        }
        let u = s.unit;
        let word = match u {
            Unit::Energy => "Énergie",
            Unit::Litres => "Carburant",
        };
        let tol = self.plan.mode.tolerance();
        let reserve = self.plan.margin_laps.max(0.0) * s.per_lap;
        let n = s.laps_left;
        let t = |r: u32| target(s.level, s.cap, reserve, n, r);
        let needed = stops_needed(s.level, s.cap, reserve, n, s.per_lap, tol)?;
        // Finir sans aucune réserve en économisant au plus `SAVE_MAX` : la réserve est un confort, pas une
        // nécessité. Monza, 21 nov. : 0,27 tour de marge à l'arrivée (sous la demi-tour de réserve) faisait
        // ajouter un arrêt et dire « box » à 4 tours de la fin, alors que l'énergie suffisait.
        let finishes_dry = |r: u32| target(s.level, s.cap, 0.0, n, r).is_some_and(|x| x.per_lap >= s.per_lap * (1.0 - SAVE_MAX));
        let mut parts: Vec<String> = vec![];
        let r = match self.stops_left {
            // À 2 tours de la fin, un arrêt ne fait que perdre du temps : on économise au maximum.
            None if n <= 2 => 0,
            None => needed,
            // Il faudrait un arrêt de plus : on garde le plan tant qu'un peu plus d'économie suffit, qu'on peut
            // finir sans réserve en levant le pied (≤ 8 %), ou qu'il reste 2 tours ou moins (un arrêt ne
            // ferait que perdre du temps).
            Some(cur) if cur < needed => {
                if t(cur).is_some_and(|x| x.per_lap >= s.per_lap * (1.0 - tol - 0.02)) || finishes_dry(cur) || n <= 2 {
                    cur
                } else {
                    let save = t(cur).map(|x| (1.0 - x.per_lap / s.per_lap) * 100.0).unwrap_or(100.0);
                    parts.push(format!("Changement de plan : {} au lieu de {cur}, il faudrait économiser {:.0} % pour tenir.", plural(needed, "arrêt"), save.min(99.0)));
                    self.stint_announced = false;
                    needed
                }
            }
            // Un arrêt de moins devient possible : seulement si c'est net.
            Some(cur) if cur > needed => {
                if t(needed).is_some_and(|x| x.per_lap >= s.per_lap * (1.0 - (tol - 0.01).max(0.0))) {
                    parts.push(format!("Changement de plan : un arrêt de moins, {} à faire.", plural(needed, "arrêt")));
                    self.stint_announced = false;
                    needed
                } else {
                    cur
                }
            }
            Some(cur) => cur,
        };
        self.stops_left = Some(r);
        // Cible : avec la réserve si l'économie reste tenable, sinon sans réserve (on finit sur la marge).
        let tg = match t(r) {
            Some(x) if x.per_lap >= s.per_lap * (1.0 - SAVE_MAX) => x,
            other => target(s.level, s.cap, 0.0, n, r).filter(|d| d.per_lap >= s.per_lap * (1.0 - SAVE_MAX)).or(other)?,
        };
        let ratio = tg.per_lap / s.per_lap;
        let verdict = if ratio < 0.995 {
            Verdict::Lift
        } else if ratio > 1.03 {
            Verdict::Push
        } else {
            Verdict::OnTarget
        };
        let mut laps_to_box = tg.box_after.filter(|_| r > 0).map(|b| b.max(1));
        // Arrêt déjà annoncé : on le garde tant que le niveau permet de l'atteindre au rythme actuel.
        match (self.committed_box, laps_to_box) {
            (Some(cb), Some(_)) => {
                let d = (cb - s.lap).max(1) as u32;
                if s.level - reserve * 0.5 >= d as f32 * s.per_lap {
                    laps_to_box = Some(d);
                } else {
                    self.committed_box = None;
                    self.box_calls = 0;
                }
            }
            (Some(_), None) => self.committed_box = None,
            _ => {}
        }
        if self.committed_box.is_none() {
            self.committed_box = laps_to_box.filter(|d| *d <= 2).map(|d| s.lap + d as i32);
        }
        let box_lap = laps_to_box.map(|b| s.lap + b as i32);
        // Niveau à régler : de quoi faire le relais suivant (relais restants équilibrés) à ta consommation,
        // plus la marge. Avec de la marge dans le plan, on remplit moins : arrêt plus court.
        // Dernier arrêt (0.61) : mêmes règles qu'à l'entrée des stands, pour que le chiffre ne change pas
        // à l'entrée à données égales : consommation du plein (la plus haute de la moyenne récente et de la
        // médiane de course) et tours après le box, fraction comprise si sa position est apprise.
        let per_fill = s.per_lap_fill.filter(|p| *p > 0.0).unwrap_or(s.per_lap).max(s.per_lap);
        let (fill, fill_laps, fill_per) = match laps_to_box {
            Some(b) if r == 1 => {
                let whole = n.saturating_sub(b) as f32;
                let laps = self.box_pos.map(|p| p.laps_after(whole)).unwrap_or(whole);
                let res = self.plan.margin_laps.max(0.0) * per_fill;
                (Some((laps * per_fill + res).min(s.cap)), Some(laps), Some(per_fill))
            }
            Some(b) => (Some(pit_fill(n.saturating_sub(b), r, s.per_lap, reserve, s.cap)), Some(n.saturating_sub(b) as f32 / r as f32), Some(s.per_lap)),
            None => (None, None, None),
        };
        // Avant l'entrée des stands, le chiffre reste « à confirmer », box appris ou non : les tours restants
        // peuvent encore bouger d'un tour (Monza 18 nov. 21:39 : 63 % à la ligne, 59 % à l'entrée).
        let fill_provisional = fill.is_some();
        let fill_fuel_l = fill.zip(s.fuel_ratio).filter(|_| u == Unit::Energy).map(|(f, r)| f * r);
        let fuel_limits = u == Unit::Energy && matches!((s.fuel_laps, s.energy_laps), (Some(f), Some(e)) if f + 0.3 < e);
        let finish_spare = (r == 0).then(|| (s.level - reserve) / s.per_lap - n as f32);
        let laps_after_stop = laps_to_box.map(|b| n.saturating_sub(b));
        let mfd_energy = s.mfd_energy.filter(|_| u == Unit::Energy);
        // Le jeu annonce des tours pour le niveau réglé au MFD : même rendement pour le niveau conseillé.
        let game_laps_for_fill = match (fill, mfd_energy, s.mfd_laps) {
            (Some(f), Some(m), Some(l)) if m >= 5.0 && l > 0.0 => Some(l * up(f) / m),
            _ => None,
        };
        let mut call = EngineerCall {
            mode: self.plan.mode,
            stops_left: r,
            stint: self.stops_done + 1,
            stints: self.stops_done + r + 1,
            target_per_lap: tg.per_lap,
            per_lap: s.per_lap,
            verdict,
            box_lap,
            laps_to_box,
            fill,
            fill_fuel_l,
            fuel_ratio: s.fuel_ratio.filter(|_| u == Unit::Energy),
            fuel_limits,
            finish_spare_laps: finish_spare,
            laps_left: n,
            mfd_energy,
            game_laps_for_fill,
            laps_after_stop,
            fill_laps,
            fill_per,
            fill_provisional,
            fill_corrected_from: None,
        };
        // Ligne franchie dans la voie avant le ravitaillement (box après la ligne, Monza) : l'arrêt a lieu
        // maintenant, pas à la fin du tour qui commence. La consigne de l'entrée des stands reste celle de
        // l'écran (la ligne n'est comptée qu'une fois ; avant 0.61, l'écran passait à un tour de moins).
        if s.in_pits && self.pit_entry_done {
            if let Some(p) = &self.last {
                call.box_lap = p.box_lap;
                call.laps_to_box = p.laps_to_box;
                call.fill = p.fill;
                call.fill_fuel_l = p.fill_fuel_l;
                call.laps_after_stop = p.laps_after_stop;
                call.game_laps_for_fill = p.game_laps_for_fill;
                call.fill_laps = p.fill_laps;
                call.fill_per = p.fill_per;
                call.fill_provisional = p.fill_provisional;
                call.fill_corrected_from = p.fill_corrected_from;
            }
        }
        let (fill, fill_fuel_l, laps_after_stop, game_laps_for_fill) = (call.fill, call.fill_fuel_l, call.laps_after_stop, call.game_laps_for_fill);
        let tgt = per(u, tg.per_lap);
        let avg = per(u, s.per_lap);
        let verdict_txt = |v: Verdict| match v {
            Verdict::Lift => format!("Tu fais {avg} : lift and coast, {} de moins par tour.", per(u, s.per_lap - tg.per_lap)),
            Verdict::OnTarget => "Tu es dans la cible.".to_string(),
            Verdict::Push if r == 0 => format!("Tu fais {avg}, {} de marge à l'arrivée : pas besoin d'économiser, roule à ton rythme.", plural((finish_spare.unwrap_or(0.0).max(0.0) + 1e-3).floor() as u32, "tour")),
            // Pas « attaque » : l'énergie ne donne pas de puissance, ne pas économiser ne fait pas gagner de temps.
            Verdict::Push => format!("Tu fais {avg} : pas besoin d'économiser, roule à ton rythme."),
        };
        if !self.stint_announced {
            let head = if r == 0 && self.stops_done == 0 {
                format!("Course sans arrêt, {}. Cible {tgt} par tour.", plural(n, "tour"))
            } else if r == 0 {
                format!("Dernier relais, {}. Cible {tgt} par tour.", plural(n, "tour"))
            } else {
                format!("Relais {} sur {}. Box à la fin du tour {}. Cible {tgt} par tour.", call.stint, call.stints, box_lap.unwrap_or(s.lap + 1))
            };
            parts.push(format!("{head} {}", verdict_txt(verdict)));
            self.stint_announced = true;
            self.last_lift_lap = s.lap;
        } else if self.last_verdict != Some(verdict) {
            parts.push(match verdict {
                Verdict::Lift => format!("{word} : tu fais {avg}, cible {tgt}. Lift and coast, {} de moins par tour.", per(u, s.per_lap - tg.per_lap)),
                Verdict::OnTarget => format!("{word} : dans la cible, {tgt} par tour."),
                Verdict::Push => format!("{word} : cible {tgt}. {}", verdict_txt(Verdict::Push)),
            });
            self.last_lift_lap = s.lap;
        } else if verdict == Verdict::Lift && s.lap - self.last_lift_lap >= 3 {
            parts.push(format!("Toujours lift and coast : {avg} pour une cible de {tgt}."));
            self.last_lift_lap = s.lap;
        }
        self.last_verdict = Some(verdict);
        // Déjà dans la voie (ligne placée dans la voie des stands) : la consigne d'entrée des stands,
        // calculée sur la distance exacte, a été donnée ; pas de second « box » sur un tour faux d'un tour.
        if s.in_pits && self.pit_entry_done {
            self.box_calls = 2;
        }
        match laps_to_box {
            Some(2) if self.box_calls < 1 => {
                let prep = match (fill, mfd_energy) {
                    (Some(f), Some(m)) if (m - up(f)).abs() >= 1.5 => format!(" Prépare le MFD : énergie {:.0} %, il est à {m:.0} %.", up(f)),
                    _ => String::new(),
                };
                parts.push(format!("Box à la fin du prochain tour.{prep}"));
                self.box_calls = 1;
            }
            Some(1) if self.box_calls < 2 => {
                let set = match (u, fill, fill_fuel_l, call.fuel_ratio) {
                    (Unit::Energy, Some(f), Some(l), Some(rt)) => format!(" Règle l'énergie à {:.0} %, ratio {}, soit {:.0} litres.", up(f), format!("{rt:.2}").replace('.', ","), l.round()),
                    (Unit::Energy, Some(f), _, _) => format!(" Règle l'énergie à {:.0} %.", up(f)),
                    (Unit::Litres, Some(f), _, _) => format!(" Mets {:.0} litres.", up(f)),
                    _ => String::new(),
                };
                // Recoupement avec le MFD du jeu : réglage actuel et tours que le jeu compte pour ce niveau.
                let mfd = match (fill, mfd_energy) {
                    (Some(f), Some(m)) => mfd_say(f, m),
                    _ => String::new(),
                };
                let game = match (game_laps_for_fill, laps_after_stop) {
                    (Some(g), Some(need)) if g + 0.5 < need as f32 => format!(" Attention, le jeu ne compte que {} avec ce niveau, il en faut {need}.", plural((g + 1e-3).floor() as u32, "tour")),
                    _ => String::new(),
                };
                // Le chiffre peut encore bouger d'ici l'entrée des stands (tours restants, rythme).
                let fin = if call.fill_provisional && fill.is_some() { " Chiffre définitif à l'entrée des stands." } else { "" };
                parts.push(format!("Box, box, ce tour.{set}{mfd}{game}{fin}"));
                self.box_calls = 2;
                self.said_fill = fill.map(up);
                // Ratio dit seulement quand il fait partie de la phrase.
                self.said_ratio = match (u, fill, fill_fuel_l, call.fuel_ratio) {
                    (Unit::Energy, Some(_), Some(_), Some(rt)) => Some((rt * 100.0).round() / 100.0),
                    _ => None,
                };
            }
            // « Box » déjà dit, et le pilote reste en piste : le niveau change à chaque tour, on le redit.
            // (Monza, 18 nov. : 72 % dits au tour 19, arrêt au tour 22 où il fallait 63 %.)
            _ if self.box_calls == 2 && !s.in_pits && !self.pit_entry_done && self.stops_left.unwrap_or(0) > 0 => {
                if let (Some(f), Some(said)) = (fill, self.said_fill) {
                    if (up(f) - said).abs() >= 1.0 {
                        let after = laps_after_stop.map(|n| format!(" pour {} après l'arrêt", plural(n, "tour"))).unwrap_or_default();
                        let what = match u {
                            Unit::Energy => format!("règle l'énergie à {:.0} %", up(f)),
                            Unit::Litres => format!("mets {:.0} litres", up(f)),
                        };
                        parts.push(format!("Toujours en piste : {what}{after}."));
                        self.said_fill = Some(up(f));
                    }
                }
            }
            Some(b) if b > 2 => self.box_calls = 0,
            _ => {}
        }
        if fuel_limits && !self.fuel_warned {
            let (f, e) = (s.fuel_laps.unwrap_or(0.0), s.energy_laps.unwrap_or(0.0));
            let fix = call.fuel_ratio.map(|r| format!(" Au prochain arrêt, ratio {}.", format!("{r:.2}").replace('.', ","))).unwrap_or_default();
            parts.push(format!("Attention, le carburant lâchera avant l'énergie : {} de carburant contre {} d'énergie.{fix}", format!("{f:.1} tours").replace('.', ","), format!("{e:.1}").replace('.', ",")));
            self.fuel_warned = true;
        }
        self.last = Some(call);
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    /// Rappel complet (commande « stratégie »).
    pub fn summary(&self, unit: Unit) -> String {
        let Some(c) = &self.last else {
            return "Stratégie annoncée au premier passage de la ligne en course.".into();
        };
        let mut t = format!("{}, {}. ", capitalize(c.mode.label()), plural(c.laps_left, "tour"));
        match (c.box_lap, c.laps_to_box) {
            (Some(b), Some(d)) => t += &format!("Relais {} sur {}, box à la fin du tour {b}, dans {}. ", c.stint, c.stints, plural(d, "tour")),
            _ => t += "Dernier relais. ",
        }
        let v = match c.verdict {
            Verdict::Lift => "lift and coast",
            Verdict::OnTarget => "dans la cible",
            Verdict::Push => "pas besoin d'économiser",
        };
        t += &format!("Cible {} par tour, tu fais {} : {v}.", per(unit, c.target_per_lap), per(unit, c.per_lap));
        match (unit, c.fill, c.fuel_ratio) {
            (Unit::Energy, Some(f), Some(r)) => t += &format!(" Au stand : énergie {:.0} %, ratio {}.", up(f), format!("{r:.2}").replace('.', ",")),
            (Unit::Energy, Some(f), None) => t += &format!(" Au stand : énergie {:.0} %.", up(f)),
            (Unit::Litres, Some(f), _) => t += &format!(" Au stand : {:.0} litres.", up(f)),
            _ => {}
        }
        if c.fuel_limits {
            t += " Attention, le carburant limite avant l'énergie.";
        }
        t
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(level: f32, per_lap: f32, laps_left: u32, lap: i32) -> RaceState {
        RaceState { unit: Unit::Energy, level, cap: 100.0, per_lap, laps_left, lap, fuel_ratio: Some(0.86), fuel_laps: None, energy_laps: None, mfd_energy: None, mfd_laps: None, in_pits: false, laps_exact: None, per_lap_fill: None, pit_time_unknown: false, lap_pct: 0.0 }
    }

    /// Chiffres relevés sur la course de Monza du 18 nov. (Cadillac, 60 min) : ligne d'arrivée dans la voie
    /// des stands, arrêt après la ligne. À la ligne, l'ingénieur comptait 12 tours après l'arrêt et demandait
    /// 54 % ; il en restait 13 (4,29 % par tour). À l'entrée des stands, la distance exacte donne 58 %.
    #[test]
    fn pit_entry_uses_the_exact_distance_left() {
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        // Fin de relais : 9 % pour 15 tours, un arrêt prévu.
        let st = RaceState { mfd_energy: Some(63.0), mfd_laps: Some(14.0), ..state(9.0, 4.29, 15, 21) };
        e.on_lap(&st);
        assert_eq!(e.stops_left(), Some(1));
        // Entrée des stands à 3 % de la ligne : 13,03 tours de course restent depuis l'arrêt.
        let pit = RaceState { in_pits: true, laps_exact: Some(13.03), laps_left: 14, lap: 23, ..st };
        let said = e.on_pit_entry(&pit).unwrap();
        // 0.61.1 : la ligne avait dit un autre chiffre, c'est une correction.
        assert_eq!(said, "Dans la voie, correction : règle l'énergie à 58 %, ratio 0,86, soit 50 litres. Ton MFD est à 63 %, 5 de trop : baisse à 58.");
        assert_eq!(e.last().unwrap().laps_after_stop, Some(13));
        // Une seule fois par arrêt, et pas de second « box » au passage de la ligne dans la voie.
        assert_eq!(e.on_pit_entry(&pit), None);
        let at_line = RaceState { in_pits: true, laps_left: 13, lap: 23, level: 2.0, ..st };
        assert!(e.on_lap(&at_line).is_none_or(|m| !m.contains("Box")));
        // MFD trop bas : le risque de panne est dit.
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        e.on_lap(&st);
        let low = RaceState { mfd_energy: Some(54.0), ..pit };
        assert!(e.on_pit_entry(&low).unwrap().ends_with("Ton MFD est à 54 %, il manque 4 : monte à 58, sinon panne avant l'arrivée."));
    }

    use crate::analysis::pit_box::{BoxKnowledge, BoxPos};

    /// Données SYNTHÉTIQUES figées (0.61) : 37 tours à 4,3 % par tour, un arrêt. Renvoie le niveau de
    /// l'écran juste avant l'entrée des stands, celui de l'entrée, et les messages dits.
    fn last_stop(e: &mut Engineer, entry_pct: f32, per_at_entry: f32) -> (f32, f32, Vec<String>) {
        let mut said = vec![];
        for lap in 1..37 {
            let n = (37 - lap) as u32;
            let st = RaceState { laps_exact: Some(n as f32), ..state(100.0 - 4.3 * lap as f32, 4.3, n, lap) };
            if let Some(m) = e.on_lap(&st) {
                said.push(m);
            }
            if e.last().and_then(|c| c.laps_to_box) == Some(1) {
                let before = e.last().unwrap().fill.unwrap();
                let pit = RaceState { in_pits: true, laps_exact: Some(n as f32 - entry_pct), lap_pct: entry_pct, per_lap: per_at_entry, level: st.level - entry_pct * 4.3, ..st };
                said.push(e.on_pit_entry(&pit).unwrap());
                return (before, e.last().unwrap().fill.unwrap(), said);
            }
        }
        panic!("aucun arrêt : {said:?}");
    }

    fn learned(pos: f32, after_line: bool) -> BoxKnowledge {
        BoxKnowledge { learned: Some(BoxPos { pos, after_line }), sessions: 2, reason: None }
    }

    /// Recette P2 : à rythme, consommation et durée d'arrêt figés, une fois la position du box apprise,
    /// le niveau à régler est le même avant l'entrée des stands et à l'entrée, des deux côtés de la ligne.
    #[test]
    fn same_setting_before_and_at_pit_entry_once_the_box_is_learned() {
        for (k, entry) in [(learned(0.008, true), 0.97), (learned(0.96, false), 0.90)] {
            let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
            e.set_box(&k);
            let (before, at, said) = last_stop(&mut e, entry, 4.3);
            assert!((before - at).abs() < 1e-3, "{k:?} : {before} avant, {at} à l'entrée");
            assert_eq!(up(before), up(at));
            // 0.61.1 : même box appris, le chiffre reste « à confirmer » jusqu'à l'entrée.
            let boxed = said.iter().find(|m| m.contains("Box, box")).unwrap();
            assert!(boxed.ends_with("Chiffre définitif à l'entrée des stands."), "{boxed}");
            assert!(said.last().unwrap().starts_with("Dans la voie : règle") && said.last().unwrap().contains(", comme annoncé"), "{said:?}");
            let c = e.last().unwrap();
            assert!(!c.fill_provisional && c.fill_corrected_from.is_none());
        }
    }

    /// 0.61.1 : box appris, mais un tour de moins à couvrir entre la ligne et l'entrée (chrono → tours près
    /// de la limite, Monza 18 nov. 21:39 : 63 % à la ligne, 59 % à l'entrée). Avant l'entrée, le chiffre
    /// reste « à confirmer » ; à l'entrée, la radio dit « correction » et l'écran garde l'ancien chiffre.
    #[test]
    fn a_changed_setting_at_pit_entry_is_said_as_a_correction() {
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        e.set_box(&learned(0.008, true));
        let st = RaceState { laps_exact: Some(15.0), ..state(9.0, 4.36, 15, 21) };
        let boxed = e.on_lap(&st).unwrap();
        assert!(boxed.contains("Box, box") && boxed.contains("64 %") && boxed.ends_with("Chiffre définitif à l'entrée des stands."), "{boxed}");
        assert!(e.last().unwrap().fill_provisional, "box appris : toujours à confirmer avant l'entrée");
        // Un tour de moins à l'entrée : 13 tours après l'arrêt au lieu de 14.
        let pit = RaceState { in_pits: true, laps_exact: Some(13.03), lap_pct: 0.97, ..st };
        let m = e.on_pit_entry(&pit).unwrap();
        assert!(m.starts_with("Dans la voie, correction : règle l'énergie à 59 %, ratio 0,86"), "{m}");
        let c = e.last().unwrap();
        assert_eq!((c.fill_provisional, c.fill_corrected_from), (false, Some(64.0)));
        assert_eq!(up(c.fill.unwrap()), 59.0);
        // Ligne franchie ensuite dans la voie : rien de plus n'est dit, la correction reste affichée.
        let lane = RaceState { in_pits: true, laps_exact: Some(13.0), ..state(8.0, 4.36, 14, 22) };
        assert!(e.on_lap(&lane).is_none_or(|m| !m.contains("règle") && !m.contains("correction")));
        assert_eq!(e.last().unwrap().fill_corrected_from, Some(64.0));
    }

    /// 0.61.1 : même niveau mais ratio changé entre le « box » et l'entrée : c'est une correction (le
    /// réglage complet du MFD change). Ratio non dit au « box » : seul le niveau compte.
    #[test]
    fn a_ratio_change_alone_is_a_correction() {
        for (said_ratio, entry_ratio, corrected) in [(Some(0.65), Some(0.66), true), (Some(0.65), Some(0.65), false), (None, Some(0.66), false)] {
            let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
            let st = RaceState { laps_exact: Some(15.0), fuel_ratio: said_ratio, ..state(9.0, 4.36, 15, 21) };
            let boxed = e.on_lap(&st).unwrap();
            assert_eq!(boxed.contains("ratio"), said_ratio.is_some(), "{boxed}");
            let pit = RaceState { in_pits: true, laps_exact: Some(14.0), lap_pct: 0.0, fuel_ratio: entry_ratio, ..st };
            let m = e.on_pit_entry(&pit).unwrap();
            assert_eq!(m.contains("correction"), corrected, "{said_ratio:?} → {entry_ratio:?} : {m}");
            assert_eq!(m.contains("comme annoncé"), !corrected, "{m}");
            assert_eq!(e.last().unwrap().fill_corrected_from.is_some(), corrected);
        }
    }

    /// 0.61.1 : pas de calcul possible à l'entrée (distance restante inconnue) : aucune annonce, le dernier
    /// chiffre reste « à confirmer ». Entrée sans « box » dit avant : la cible seule, ni confirmation ni correction.
    #[test]
    fn no_entry_calculation_keeps_the_setting_to_confirm_and_nothing_said_gives_the_target_alone() {
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        let st = RaceState { laps_exact: Some(15.0), ..state(9.0, 4.36, 15, 21) };
        e.on_lap(&st);
        let pit = RaceState { in_pits: true, laps_exact: None, lap_pct: 0.97, ..st };
        assert_eq!(e.on_pit_entry(&pit), None);
        assert!(e.last().unwrap().fill_provisional);
        // Rien dit avant l'entrée.
        // Rien dit avant l'entrée : arrêt avancé de deux tours sur le plan (pas encore de « box, box »).
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        let early = RaceState { laps_exact: Some(17.0), ..state(18.0, 4.36, 17, 19) };
        let m = e.on_lap(&early);
        assert!(e.last().unwrap().laps_to_box.unwrap() >= 2 && m.as_deref().is_none_or(|m| !m.contains("Box, box")), "{m:?} {:?}", e.last());
        let pit = RaceState { in_pits: true, laps_exact: Some(16.03), lap_pct: 0.97, ..early };
        let m = e.on_pit_entry(&pit).unwrap();
        assert!(m.starts_with("Dans la voie : règle") && !m.contains("comme annoncé") && !m.contains("correction"), "{m}");
        assert_eq!(e.last().unwrap().fill_corrected_from, None);
    }

    /// Position inconnue (première course ici) : le calcul reste celui d'avant, marqué provisoire, et la
    /// radio dit que le chiffre définitif vient à l'entrée. Le rythme qui change avant l'entrée est
    /// toujours corrigé à l'entrée.
    #[test]
    fn unknown_box_stays_provisional_and_a_real_change_is_still_corrected() {
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        let (before, at, said) = last_stop(&mut e, 0.97, 4.3);
        assert!(said.iter().any(|m| m.contains("Box, box") && m.ends_with("Chiffre définitif à l'entrée des stands.")), "{said:?}");
        // Sans position : 0,03 tour de la ligne en plus à l'entrée, moins de 1 point d'écart.
        assert!(at > before && at - before < 1.0, "{before} → {at}");
        // Changement de rythme entre la ligne et l'entrée : le chiffre change à l'entrée.
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        e.set_box(&learned(0.008, true));
        let (before, at, said) = last_stop(&mut e, 0.97, 4.6);
        assert!(up(at) > up(before), "{before} → {at}");
        assert!(!said.last().unwrap().contains("comme annoncé"));
    }

    /// Dernier arrêt : la consigne de ligne prend la même consommation que l'entrée des stands (la plus
    /// haute de la moyenne récente et de la médiane de course, 0.43). Rejeu Monza 18 nov. 20:10 avant
    /// 0.61 : 62,6 % à la ligne (4,32 %/tour), 64 % à l'entrée (médiane 4,36 %/tour).
    #[test]
    fn last_stop_line_setting_uses_the_fill_consumption() {
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        e.on_lap(&RaceState { per_lap_fill: Some(4.36), ..state(9.0, 4.32, 15, 21) });
        let c = e.last().unwrap();
        assert_eq!((c.stops_left, c.laps_to_box, c.fill_per), (1, Some(1), Some(4.36)));
        assert!((c.fill.unwrap() - (14.0 * 4.36 + 0.5 * 4.36)).abs() < 1e-3, "{:?}", c.fill);
        assert_eq!(up(c.fill.unwrap()), 64.0);
    }

    /// Box de cette course différent de celui appris (autre garage) : la suite de la course redevient
    /// provisoire ; un box concordant ne change rien.
    #[test]
    fn a_box_change_in_the_race_makes_the_line_setting_provisional() {
        let mut e = Engineer::new(EngineerPlan::default());
        e.set_box(&learned(0.008, true));
        e.box_seen(BoxPos { pos: 0.012, after_line: true });
        assert!(e.box_pos().is_some());
        e.box_seen(BoxPos { pos: 0.96, after_line: false });
        assert_eq!(e.box_pos(), None);
        e.reset();
        assert_eq!(e.box_pos(), None, "le box redevient connu seulement par l'apprentissage");
    }

    /// Ligne franchie dans la voie avant le ravitaillement (box après la ligne) : la ligne n'est comptée
    /// qu'une fois. Avant 0.61, l'écran passait à un tour de moins (rejeu Monza 18 nov. 20:10 : 64 % à
    /// l'entrée, puis 58,6 % affichés dans la voie).
    #[test]
    fn the_line_crossed_in_the_pit_lane_is_counted_once() {
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        let (_, at, _) = last_stop(&mut e, 0.97, 4.3);
        let lap = e.last().unwrap().box_lap.unwrap();
        // Passage de ligne dans la voie : un tour de moins à couvrir, toujours pas ravitaillé.
        let n = (37 - lap) as u32;
        let lane = RaceState { in_pits: true, laps_exact: Some(n as f32), ..state(100.0 - 4.3 * lap as f32, 4.3, n, lap) };
        let m = e.on_lap(&lane);
        assert!(m.as_deref().is_none_or(|m| !m.contains("Box") && !m.contains("règle")), "{m:?}");
        let c = e.last().unwrap();
        assert_eq!((c.fill, c.laps_after_stop), (Some(at), Some(n)));
    }

    /// Simple traversée de la voie (pénalité, pas de plein) : l'arrêt prévu reste à faire, sa consigne
    /// d'entrée sera redonnée ; une entrée en double ne la répète pas.
    #[test]
    fn a_drive_through_keeps_the_planned_stop_and_its_entry_call() {
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        let st = RaceState { laps_exact: Some(15.0), ..state(9.0, 4.29, 15, 21) };
        e.on_lap(&st);
        let pit = RaceState { in_pits: true, laps_exact: Some(14.03), lap_pct: 0.97, ..st };
        assert!(e.on_pit_entry(&pit).is_some());
        assert_eq!(e.on_pit_entry(&pit), None, "une seule annonce par entrée");
        e.on_pit_exit();
        assert_eq!(e.stops_left(), Some(1));
        assert!(e.on_pit_entry(&pit).is_some(), "consigne redonnée à la vraie entrée");
        // Ravitaillement fait : plus d'annonce d'entrée pour cet arrêt.
        e.observe(5.0);
        e.observe(60.0);
        e.on_pit_exit();
        assert_eq!((e.stops_done(), e.stops_left()), (1, Some(0)));
        assert_eq!(e.on_pit_entry(&pit), None);
    }

    /// Données SYNTHÉTIQUES reprenant les chiffres de la course de Monza du 21 nov. (fichier non versé au
    /// corpus) : arrêt fin du tour 21, 65 % réglés, 4,5 % par tour puis 4,7 % sur les 3 derniers tours,
    /// arrivée avec ≈ 0,3 tour d'énergie. Avant correction, la marge fine (sous la demi-tour de réserve)
    /// faisait basculer le plan : « 1 arrêt au lieu de 0 », « un arrêt de moins », puis « Box, box » à
    /// 4 tours de l'arrivée.
    fn final_stint(mode: EngineerMode) -> Vec<(i32, String)> {
        let mut e = Engineer::new(EngineerPlan { mode, margin_laps: 0.5 });
        let mut said = vec![];
        // Fin du premier relais : un arrêt prévu.
        if let Some(m) = e.on_lap(&state(9.0, 4.4, 15, 21)) {
            said.push((21, m));
        }
        // Ravitaillement : 4 % → 65 %.
        e.observe(4.0);
        e.observe(30.0);
        e.observe(65.0);
        e.observe(64.9);
        // 14,5 tours après l'arrêt à 4,4 % : 63,8 % consommés, 1,2 % (0,27 tour) à l'arrivée.
        let mut level = 65.0 - 0.5 * 4.4f32;
        for lap in 22..=35 {
            let c = if lap >= 33 { 4.55 } else { 4.35 };
            level -= c;
            let st = RaceState { per_lap_fill: Some(4.4), ..state(level, if lap >= 34 { 4.5 } else { 4.4 }, (35 - lap) as u32, lap) };
            if let Some(m) = e.on_lap(&st) {
                said.push((lap, m));
            }
        }
        said
    }

    #[test]
    fn thin_final_margin_never_adds_a_stop_after_the_last_one() {
        for mode in [EngineerMode::Auto, EngineerMode::Attack, EngineerMode::Save] {
            let said = final_stint(mode);
            let after: Vec<&(i32, String)> = said.iter().filter(|(l, _)| *l >= 22).collect();
            assert!(after.iter().all(|(_, m)| !m.contains("Changement de plan") && !m.contains("Box")), "{mode:?} : {said:?}");
            // La marge fine se gère en levant le pied, avec une cible chiffrée et tenable (≤ 8 % d'économie).
            for (_, m) in &after {
                if let Some(t) = m.split("cible ").nth(1).and_then(|r| r.split(' ').next()).and_then(|v| v.replace(',', ".").parse::<f32>().ok()) {
                    assert!((4.4 * (1.0 - 0.08) - 0.01..=4.4 * 1.2).contains(&t), "{mode:?} : cible {t} dans « {m} »");
                }
            }
        }
    }

    /// Données synthétiques : vraiment court (il manque 20 % à 6 tours de l'arrivée). Un arrêt de plus reste
    /// annoncé ; à 2 tours de l'arrivée, plus jamais de « box » : économiser au maximum.
    #[test]
    fn a_real_shortfall_still_calls_a_stop_but_never_in_the_last_two_laps() {
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Auto, margin_laps: 0.5 });
        assert!(e.on_lap(&state(9.0, 4.5, 16, 21)).is_some());
        e.observe(4.0);
        e.observe(30.0);
        e.observe(50.0);
        e.observe(49.9);
        let m = e.on_lap(&state(22.0, 4.5, 6, 31)).unwrap();
        assert!(m.contains("Changement de plan"), "{m}");
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Auto, margin_laps: 0.5 });
        e.on_lap(&state(9.0, 4.5, 16, 21));
        e.observe(4.0);
        e.observe(50.0);
        e.observe(49.9);
        let m = e.on_lap(&state(7.0, 4.5, 2, 35)).unwrap_or_default();
        assert!(!m.contains("Box") && !m.contains("Changement de plan"), "{m}");
        // Apex démarré à 2 tours de la fin (pas de plan) : pas de « box » non plus.
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Auto, margin_laps: 0.5 });
        let m = e.on_lap(&state(7.0, 4.5, 2, 35)).unwrap_or_default();
        assert!(!m.contains("Box"), "{m}");
    }

    /// Données synthétiques sur le schéma de Monza (18 nov.) : « box » dit, le pilote reste en piste deux
    /// tours de plus. Le niveau baisse à chaque tour : il est redit, sinon le pilote règle le premier.
    #[test]
    fn says_the_new_fill_when_the_driver_stays_out() {
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        let mut said: Vec<(i32, String)> = vec![];
        let mut boxed = None;
        for lap in 1..=40 {
            if boxed.is_some_and(|b| lap > b + 2) {
                break;
            }
            let st = state(98.0 - 3.2 * lap as f32, 3.2, (41 - lap) as u32, lap);
            if let Some(m) = e.on_lap(&st) {
                if m.contains("Box, box") {
                    boxed = Some(lap);
                }
                said.push((lap, m));
            }
        }
        let boxed = boxed.expect("box");
        let again: Vec<&String> = said.iter().filter(|(l, _)| *l > boxed).map(|(_, m)| m).filter(|m| m.contains("Toujours en piste")).collect();
        assert!(!again.is_empty(), "{said:?}");
        // Chaque rappel donne le niveau recalculé et les tours après l'arrêt.
        let fill = up(e.last().unwrap().fill.unwrap());
        let n = e.last().unwrap().laps_after_stop.unwrap();
        assert_eq!(again.last().unwrap().as_str(), format!("Toujours en piste : règle l'énergie à {fill:.0} % pour {n} tours après l'arrêt."));
        // Une fois dans la voie, plus de rappel.
        let pit = RaceState { in_pits: true, ..state(2.0, 3.2, (41 - boxed - 3) as u32, boxed + 3) };
        assert!(e.on_lap(&pit).is_none_or(|m| !m.contains("Toujours en piste")));
    }

    /// Course au temps sans temps d'arrêt connu : l'ingénieur le dit au lieu de compter 0 s en silence.
    #[test]
    fn says_when_the_pit_time_is_unknown() {
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        let st = RaceState { pit_time_unknown: true, ..state(9.0, 4.29, 15, 21) };
        e.on_lap(&st);
        let pit = RaceState { in_pits: true, laps_exact: Some(13.03), laps_left: 14, lap: 23, ..st };
        assert!(e.on_pit_entry(&pit).unwrap().ends_with("Temps d'arrêt inconnu sur ce circuit : niveau calculé sans le temps au stand, il peut compter un tour de trop."));
    }

    /// Rejeu de la course de Monza du 18 nov. (21 h 39) : 4,27 % en moyenne sur les 3 derniers tours, 4,30 %
    /// en médiane de course, 13,01 tours après l'entrée des stands. Avec la moyenne récente : 58 %, arrivée
    /// à 0,16 tour (la fin de course a consommé 4,40 %). Avec la médiane : 59 %, arrivée à 0,39 tour.
    #[test]
    fn pit_entry_fill_uses_the_race_median_when_it_is_higher() {
        let run = |fill_per: Option<f32>| {
            let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
            let st = RaceState { per_lap_fill: fill_per, ..state(9.0, 4.27, 15, 21) };
            e.on_lap(&st);
            let pit = RaceState { in_pits: true, laps_exact: Some(13.01), laps_left: 14, lap: 23, ..st };
            e.on_pit_entry(&pit).unwrap()
        };
        assert!(run(None).starts_with("Dans la voie, correction : règle l'énergie à 58 %"), "{}", run(None));
        assert!(run(Some(4.30)).starts_with("Dans la voie, correction : règle l'énergie à 59 %"), "{}", run(Some(4.30)));
        // Médiane plus basse que la moyenne récente (lift demandé, ou fin de relais plus lente) : la récente reste.
        assert_eq!(run(Some(4.10)), run(None));
    }

    /// Données synthétiques. Fin de relais avec le MFD lu dans le jeu : l'ingénieur dit s'il est bon,
    /// et prévient quand le jeu compte moins de tours que nécessaire avec le niveau conseillé.
    #[test]
    fn checks_the_game_mfd_before_the_stop() {
        let run = |mfd: f32, mfd_laps: f32| {
            let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
            let mut said = vec![];
            // 40 tours à 3,2 % : un arrêt, box quand le niveau ne couvre plus le tour suivant.
            for lap in 1..=40 {
                let st = RaceState { mfd_energy: Some(mfd), mfd_laps: Some(mfd_laps), ..state(98.0 - 3.2 * lap as f32, 3.2, (41 - lap) as u32, lap) };
                if let Some(m) = e.on_lap(&st) {
                    said.push(m);
                }
                if said.last().is_some_and(|m| m.contains("Box, box")) {
                    break;
                }
            }
            (said, e.last().cloned().unwrap())
        };
        // MFD laissé à 100 % (26 tours selon le jeu, soit 3,85 % par tour) : à changer, mais le jeu compte assez de tours.
        let (said, call) = run(100.0, 26.0);
        let fill = up(call.fill.unwrap());
        let need = call.laps_after_stop.unwrap();
        assert!(said.iter().any(|m| m.contains(&format!("Box à la fin du prochain tour. Prépare le MFD : énergie {fill:.0} %, il est à 100 %."))), "{said:?}");
        let last = said.last().unwrap();
        assert!(last.contains(&format!("Ton MFD est à 100 %, {:.0} de trop : baisse à {fill:.0}.", 100.0 - fill)), "{last}");
        let g = call.game_laps_for_fill.unwrap();
        assert!((g - 26.0 * fill / 100.0).abs() < 1e-3, "{g}");
        // MFD déjà au bon niveau ; le jeu compte moins de tours qu'il n'en faut : alerte chiffrée.
        let (said, call) = run(fill, need as f32 - 2.0);
        let last = said.last().unwrap();
        assert!(last.contains("Ton MFD est déjà bon."), "{last}");
        assert!(last.contains(&format!("Attention, le jeu ne compte que {} tours avec ce niveau, il en faut {need}.", need - 2)), "{last}");
        assert_eq!(call.mfd_energy, Some(fill));
    }

    /// Course de 6 h à Spa, 4,8 % par tour : l'ingénieur annonce le relais, puis appelle au stand.
    #[test]
    fn announces_the_stint_then_calls_the_box() {
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        let first = e.on_lap(&state(95.2, 4.8, 104, 1)).unwrap();
        assert!(first.starts_with("Relais 1 sur 6. Box à la fin du tour"), "{first}");
        assert!(first.contains("pas besoin d'économiser, roule à ton rythme"), "{first}");
        assert_eq!(e.last().unwrap().stops_left, 5);
        // Tours suivants à la même consommation : on ne parle plus avant l'appel au stand.
        let (mut level, mut lap) = (95.2f32, 1);
        let mut said = vec![];
        while lap < 40 && !said.last().is_some_and(|(_, m): &(i32, String)| m.contains("Box, box")) {
            lap += 1;
            level -= 4.8;
            if let Some(m) = e.on_lap(&state(level, 4.8, (105 - lap) as u32, lap)) {
                said.push((lap, m));
            }
        }
        let (bl, last) = said.last().unwrap().clone();
        // 5 arrêts sans économiser laissent de la marge : relais suivant d'environ 17 tours, on ne remplit
        // pas à 100 % (arrêt plus court).
        let fill = e.last().unwrap().fill.unwrap();
        assert!(fill > 17.0 * 4.8 && fill < 95.0, "{fill}");
        assert!(last.contains(&format!("Box, box, ce tour. Règle l'énergie à {:.0} %, ratio 0,86, soit {:.0} litres.", up(fill), (fill * 0.86).round())), "{said:?}");
        assert!(said.iter().any(|(l, m)| *l == bl - 1 && m.contains("Box à la fin du prochain tour")), "{said:?}");
        assert_eq!(said.len(), 2, "{said:?}");
        // On arrive au stand avec la marge : le tour de l'arrêt se boucle sans tomber à 0.
        assert!(level - 4.8 >= 2.4 - 1e-3, "{level}");
        // Ravitaillement au stand : le relais suivant est annoncé.
        let low = (level - 4.8) as f64;
        for k in 0..40 {
            e.observe(low + k as f64 * 2.5);
        }
        e.observe(99.0);
        assert_eq!(e.stops_done(), 1);
        let m = e.on_lap(&state(97.0, 4.8, (105 - bl - 2) as u32, bl + 2)).unwrap();
        assert!(m.starts_with("Relais 2 sur 6"), "{m}");
    }

    #[test]
    fn asks_to_lift_when_the_plan_needs_it_and_says_when_back_on_target() {
        // Plan économie : un arrêt de moins si l'on économise ~3 %.
        let mut e = Engineer::new(EngineerPlan { mode: EngineerMode::Save, margin_laps: 0.5 });
        let m = e.on_lap(&state(97.6, 4.8, 104, 0)).unwrap();
        assert!(m.contains("lift and coast"), "{m}");
        assert_eq!(e.last().unwrap().verdict, Verdict::Lift);
        assert_eq!(e.last().unwrap().stops_left, 4);
        // Le pilote économise : retour dans la cible, dit une fois.
        let t = e.last().unwrap().target_per_lap;
        let m = e.on_lap(&state(97.6 - t, t, 103, 1)).unwrap();
        assert!(m.starts_with("Énergie : dans la cible"), "{m}");
        assert!(e.on_lap(&state(97.6 - 2.0 * t, t, 102, 2)).is_none());
        // Mode attaque sur la même course : pas d'économie demandée.
        let mut a = Engineer::new(EngineerPlan { mode: EngineerMode::Attack, margin_laps: 0.5 });
        a.on_lap(&state(97.6, 4.8, 104, 0));
        assert_eq!(a.last().unwrap().stops_left, 5);
        assert_ne!(a.last().unwrap().verdict, Verdict::Lift);
    }

    #[test]
    fn last_stint_with_margin_says_push_and_low_ratio_is_flagged() {
        let mut e = Engineer::new(EngineerPlan::default());
        // 10 tours à faire, 60 % à 4,8 : 12,5 tours possibles.
        let mut s = state(60.0, 4.8, 10, 40);
        s.fuel_laps = Some(9.0);
        s.energy_laps = Some(12.5);
        let m = e.on_lap(&s).unwrap();
        assert!(m.starts_with("Course sans arrêt, 10 tours"), "{m}");
        assert!(m.contains("de marge à l'arrivée : pas besoin d'économiser"), "{m}");
        assert!(m.contains("le carburant lâchera avant l'énergie"), "{m}");
        assert!(e.last().unwrap().fuel_limits);
        assert!(e.summary(Unit::Energy).contains("carburant limite"));
    }

    /// Confiance : à consommation constante, l'ingénieur appelle au stand aux tours du calculateur et
    /// fait régler les mêmes niveaux (6 h à Spa, 4,8 % par tour ; plan attaque et plan économie).
    #[test]
    fn live_calls_match_the_calculator() {
        use crate::analysis::strategy::{plan, PlanKind, RaceLength, StrategyInput};
        let s = plan(&StrategyInput { length: RaceLength::Laps(104), unit: Unit::Energy, per_lap: 4.8, lap_time_s: 210.0, tank: Some(100.0), margin_laps: 0.5, formation_laps: 0.5, fuel_ratio: None, fuel_tank: None, top_class: false, pit_loss_s: None });
        for (mode, kind) in [(EngineerMode::Attack, PlanKind::Attack), (EngineerMode::Save, PlanKind::Save)] {
            let o = s.options.iter().find(|o| o.kind == kind).unwrap();
            let c = if kind == PlanKind::Save { o.target_per_lap } else { 4.8 };
            let expected: Vec<(i32, i32)> = o.stints.windows(2).map(|w| (w[0].to_lap as i32, up(w[1].amount) as i32)).collect();
            let mut e = Engineer::new(EngineerPlan { mode, margin_laps: 0.5 });
            let (mut level, mut lap, mut got) = (100.0 - 0.5 * 4.8, 0i32, vec![]);
            while lap < 104 {
                let mut st = state(level, c, (104 - lap) as u32, lap);
                // Le plan économie est calculé sur ta consommation habituelle : l'ingénieur la connaît.
                st.per_lap = c;
                e.on_lap(&st);
                let call = e.last().unwrap().clone();
                lap += 1;
                level -= c;
                if call.laps_to_box == Some(1) {
                    let fill = call.fill.unwrap();
                    got.push((lap, up(fill) as i32));
                    for k in 0..=40 {
                        e.observe((level + (fill - level) * k as f32 / 40.0) as f64);
                    }
                    level = fill;
                }
                assert!(level >= 0.0, "{mode:?} tour {lap} : {level}");
            }
            assert_eq!(got, expected, "{mode:?}");
        }
    }

    #[test]
    fn does_not_flip_flop_between_plans() {
        // Juste à la limite d'un arrêt de moins (mode auto, 4 %) : un tour un peu plus gourmand ne
        // fait pas changer le plan, il demande juste un peu plus de lift.
        let mut e = Engineer::new(EngineerPlan::default());
        e.on_lap(&state(97.6, 4.8, 104, 0));
        let r = e.last().unwrap().stops_left;
        e.on_lap(&state(92.6, 4.85, 103, 1));
        assert_eq!(e.last().unwrap().stops_left, r);
    }
}
