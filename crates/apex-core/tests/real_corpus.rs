//! Non-régression sur de vraies séances (corpus privé `apex-corpus`, préparé par l'exemple
//! `corpus_prepare` : pilotes anonymisés, fichiers compressés).
//!
//! `APEX_CORPUS_DIR=<dossier> cargo test -p apex-core --test real_corpus -- --nocapture`
//! Sans la variable, le test est ignoré.
//!
//! Pour chaque fichier, tout le parcours de l'app est rejoué : import, analyse de séance, comparaison
//! de tours et conseils, contexte du débrief IA, stratégie carburant, et (iRacing) coach radio rejoué
//! comme en direct. Le résultat est figé dans `tests/corpus/<fichier>.json` (chiffres seulement,
//! aucun nom) et comparé à chaque passage, avec une tolérance numérique (Linux et Windows ne
//! calculent pas les flottants au bit près).
//!
//! Un changement voulu : `APEX_UPDATE_SNAPSHOTS=1` réécrit les instantanés ; l'écart apparaît dans la PR.
//!
//! Règle produit vérifiée au passage : tout conseil s'appuie sur un chiffre mesuré.

use apex_core::live_coach::{CoachMessageKind, LiveCoach};
use apex_core::model::LapKind;
use apex_core::service::{AppService, StrategyOverrides};
use apex_core::storage::InsertOutcome;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};

fn has_digit(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit())
}

/// Arrondit les flottants pour des instantanés lisibles et stables.
fn round(v: Value) -> Value {
    match v {
        Value::Number(n) if n.is_f64() => {
            let x = n.as_f64().unwrap();
            json!((x * 1000.0).round() / 1000.0)
        }
        Value::Array(a) => Value::Array(a.into_iter().map(round).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, round(v))).collect()),
        v => v,
    }
}

/// Écarts entre deux instantanés : chemins JSON, tolérance relative de 0,1 % (ou 0,002 en absolu).
fn diff(path: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            if (x - y).abs() > 0.002_f64.max(x.abs().max(y.abs()) * 1e-3) {
                out.push(format!("{path} : {x} → {y}"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                diff(&format!("{path}.{k}"), x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), out);
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                out.push(format!("{path} : {} éléments → {}", x.len(), y.len()));
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                diff(&format!("{path}[{i}]"), p, q, out);
            }
        }
        _ if a != b => out.push(format!("{path} : {a} → {b}")),
        _ => {}
    }
}

fn unpack(src: &Path, dir: &Path) -> PathBuf {
    let name = src.file_name().unwrap().to_string_lossy().trim_end_matches(".gz").to_string();
    let dest = dir.join(name);
    let mut b = vec![];
    flate2::read::GzDecoder::new(std::fs::File::open(src).unwrap()).read_to_end(&mut b).unwrap();
    std::fs::write(&dest, b).unwrap();
    dest
}

/// Tout ce que l'app calcule pour une séance, en chiffres. `rule` collecte les conseils sans chiffre.
fn snapshot(svc: &AppService, id: i64, file: &Path, rule: &mut Vec<String>) -> Value {
    let d = svc.session_detail(id).unwrap();
    let m = &d.meta;
    let laps: Vec<Value> = d
        .laps
        .iter()
        .map(|l| json!({ "n": l.meta.number, "kind": l.meta.kind, "time": l.meta.lap_time_s, "validity": l.meta.validity, "clean": l.clean, "sectors": l.meta.sector_times_s, "fuel": l.meta.fuel_used_l }))
        .collect();
    let lap_id = |n: i32| d.laps.iter().find(|l| l.meta.number == n).map(|l| l.id);
    let num = |id: Option<i64>| id.and_then(|i| d.laps.iter().find(|l| l.id == i)).map(|l| l.meta.number);

    // Comparaison par défaut de l'écran séance : référence d'analyse contre le tour lancé complet le
    // plus lent parmi les autres (celui où il y a le plus à apprendre), et contre le 2e meilleur.
    let reference = d.analysis_reference_lap_id;
    let mut flying: Vec<_> = d.laps.iter().filter(|l| l.meta.kind == LapKind::Flying && l.meta.lap_time_s.is_some() && Some(l.id) != reference).collect();
    flying.sort_by(|a, b| a.meta.lap_time_s.partial_cmp(&b.meta.lap_time_s).unwrap());
    let mut comparisons = vec![];
    for cmp in [flying.first(), flying.last()].into_iter().flatten() {
        let Some(r) = reference else { break };
        let c = svc.compare(r, cmp.id, 5.0).unwrap();
        for i in &c.insights {
            let numbers = has_digit(&i.recommendation) || has_digit(&i.explanation) || i.evidence.iter().any(|e| has_digit(&e.delta));
            if !numbers {
                rule.push(format!("{} tour {} « {} » : aucun chiffre", file.display(), cmp.meta.number, i.title));
            }
        }
        // Phases : bornes ordonnées, dans la fenêtre du virage, sans chevauchement, somme = écart du virage.
        let mut last_end = 0.0f32;
        for k in &c.corners {
            for p in &k.phases {
                if p.range_m[0] < last_end - 0.01 || p.range_m[1] <= p.range_m[0] || p.range_m[1] > k.corner.exit_m + 0.01 {
                    rule.push(format!("{} tour {} {} : phase {:?} mal bornée {:?}", file.display(), cmp.meta.number, k.corner.name, p.phase, p.range_m));
                }
                last_end = p.range_m[1];
            }
            // Freinage : aucun écart sans point mesuré des deux côtés ; une raison quand il manque ; la phrase cite un chiffre.
            let b = &k.braking;
            if b.brake_gap_m.is_some() != (b.reference.is_some() && b.compared.is_some()) {
                rule.push(format!("{} tour {} {} : écart de freinage sans les deux points mesurés", file.display(), cmp.meta.number, k.corner.name));
            }
            if b.brake_gap_m.is_none() && b.missing.is_none() {
                rule.push(format!("{} tour {} {} : freinage non comparé sans raison", file.display(), cmp.meta.number, k.corner.name));
            }
            if !k.braking_sentence.starts_with("Aucun écart") && !k.braking_sentence.starts_with("Freinage non comparé") && !has_digit(&k.braking_sentence) {
                rule.push(format!("{} tour {} {} : phrase de freinage sans chiffre « {} »", file.display(), cmp.meta.number, k.corner.name, k.braking_sentence));
            }
            let sum: f32 = k.phases.iter().map(|p| p.delta_s).sum();
            if !k.phases.is_empty() && (sum - k.time_delta_s).abs() > 0.005 {
                rule.push(format!("{} tour {} {} : phases {sum:.3} s ≠ virage {:.3} s", file.display(), cmp.meta.number, k.corner.name, k.time_delta_s));
            }
        }
        comparisons.push(json!({
            "reference": num(Some(r)),
            "compared": cmp.meta.number,
            "delta_end_s": c.delta_s.last(),
            "warnings": c.warnings,
            "corners": c.corners.iter().map(|k| json!({ "apex_m": k.corner.apex_m, "dt": k.time_delta_s, "min_ref": k.reference.min_speed_kmh, "min_cmp": k.compared.min_speed_kmh, "phases": k.phases.iter().map(|p| json!([p.phase, p.range_m, p.delta_s])).collect::<Vec<_>>(), "braking": json!([k.braking.brake_gap_m, k.braking.min_speed_gap_kmh, k.braking.throttle_gap_m, k.braking.missing]), "sentence": k.braking_sentence })).collect::<Vec<_>>(),
            "insights": c.insights.iter().map(|i| json!({ "id": i.id, "title": i.title, "priority": i.priority, "gain": i.est_gain_s, "segment": i.segment, "recommendation": i.recommendation, "evidence": i.evidence.iter().map(|e| [&e.label, &e.reference, &e.compared, &e.delta]).collect::<Vec<_>>(), "confidence": i.confidence })).collect::<Vec<_>>(),
        }));
    }

    // Plan d'attaque : 3 virages au plus, chaque repère chiffré, tiré d'un tour de la séance.
    if d.attack.len() > 3 {
        rule.push(format!("{} plan d'attaque : {} virages (3 au plus)", file.display(), d.attack.len()));
    }
    for a in &d.attack {
        if !has_digit(&a.text) || !d.laps.iter().any(|l| l.meta.number == a.best_lap) {
            rule.push(format!("{} plan d'attaque « {} » : sans chiffre ou tour inconnu", file.display(), a.text));
        }
    }
    for a in d.debrief.iter().flat_map(|x| &x.actions) {
        if !has_digit(&a.detail) {
            rule.push(format!("{} débrief « {} » : aucun chiffre", file.display(), a.title));
        }
    }

    // Diagnostic setup (LMU) : chiffres seulement ; tout constat cite un chiffre mesuré.
    let setup_diag = (m.sim == apex_core::model::SimId::Lmu).then(|| svc.setup_diagnosis(id).unwrap()).map(|g| {
        for f in g.tyre_findings.iter().chain(&g.height_findings) {
            if !has_digit(&f.text) || f.laps == 0 {
                rule.push(format!("{} diagnostic « {} » : aucun chiffre mesuré", file.display(), f.text));
            }
        }
        json!({
            "laps": g.laps_used,
            "tyres": g.tyres.iter().map(|t| json!([t.wheel, t.outer.as_ref().map(|x| x.value), t.middle.as_ref().map(|x| x.value), t.inner.as_ref().map(|x| x.value), t.carcass.as_ref().map(|x| x.value), t.pressure_hot.as_ref().map(|x| x.value)])).collect::<Vec<_>>(),
            "tyre_findings": g.tyre_findings.iter().map(|f| &f.text).collect::<Vec<_>>(),
            "brakes": g.brakes.iter().map(|b| json!([b.wheel, b.median.as_ref().map(|x| x.value), b.peak.as_ref().map(|x| x.value)])).collect::<Vec<_>>(),
            "heights": g.heights.iter().map(|h| json!([h.wheel, h.median.as_ref().map(|x| x.value), h.low.as_ref().map(|x| x.value), h.spikes_under_5mm, h.low_zone])).collect::<Vec<_>>(),
            "height_findings": g.height_findings.iter().map(|f| &f.text).collect::<Vec<_>>(),
            "balance": g.balance.iter().map(|b| json!([b.corner, b.phase, b.trend, b.ratio.value, b.ratio.laps])).collect::<Vec<_>>(),
            "locks": g.locks.len(),
            "setup_rows": g.setup.len(),
            "missing": g.missing,
        })
    });

    // Ingénieur rejoué comme en direct (courses LMU avec fin de chrono, 0.38+) : à chaque arrêt, ce qu'il
    // annonce à l'entrée des stands, et ce qui serait resté à l'arrivée en le suivant. Cible : 0,3 à 0,8 tour.
    let engineer = (m.sim == apex_core::model::SimId::Lmu && m.kind == apex_core::model::SessionKind::Race)
        .then(|| apex_core::ingest::lmu::decode(&std::fs::read(file).unwrap()).unwrap())
        .filter(|r| r.laps.iter().any(|e| e.time_remain_s.is_some()))
        .map(|r| {
            let hint = svc.engineer_hint(m);
            let rep = apex_core::engineer_replay::replay_with_box(&r, hint.plan, hint.pit_loss_s, &hint.pit_box);
            // Ligne comptée une fois (0.61) : dans la voie, avant le ravitaillement, l'écran garde la consigne
            // de l'entrée des stands.
            // 0.61.1 : un niveau dit avant l'entrée puis changé à l'entrée doit être dit comme une correction.
            for s in &rep.stops {
                if let (Some(p), Some(e)) = (s.said_update.or(s.said_box), s.said_entry) {
                    if p != e && !s.said_correction {
                        rule.push(format!("{} arrêt T{} : {p} % dits avant l'entrée, {e} % à l'entrée sans « correction »", file.display(), s.lap));
                    }
                }
            }
            for s in rep.stops.iter().filter(|s| s.lane_changed) {
                rule.push(format!("{} arrêt T{} : niveau affiché changé dans la voie avant le ravitaillement", file.display(), s.lap));
            }
            for (l, m) in &rep.after_last_stop {
                rule.push(format!("{} T{l} : consigne après le dernier arrêt « {m} »", file.display()));
            }
            // Plein jugé seulement contre une arrivée prouvée (0.60.1) : sinon la distance réelle est celle du
            // dernier passage enregistré (fin tronquée, tour de décélération), non évaluable.
            for s in rep.judged_stops() {
                match s.spare_laps_if_announced {
                    Some(x) if (0.3..=0.8).contains(&x) => {}
                    x => rule.push(format!("{} arrêt T{} : arrivée {x:?} tour(s) en suivant l'ingénieur ({:?} % annoncés, {:.1} nécessaires), hors 0,3–0,8", file.display(), s.lap, s.announced, s.needed)),
                }
            }
            json!({
                "pit_loss": hint.pit_loss_s,
                "stops": rep.stops.iter().map(|s| json!({ "lap": s.lap, "set": s.set, "announced": s.announced, "needed": s.needed, "laps_est": s.laps_est, "laps_true": s.laps_true, "per_est": s.per_lap_est, "per_true": s.per_lap_true, "spare_if_announced": s.spare_laps_if_announced, "spare_actual": s.spare_laps_actual, "evaluable": s.evaluable, "box_seen": s.box_seen, "before_entry": s.before_entry, "before_provisional": s.before_provisional, "change_distance": s.change_distance, "change_consumption": s.change_consumption, "said_box": s.said_box, "said_update": s.said_update, "said_entry": s.said_entry, "said_correction": s.said_correction })).collect::<Vec<_>>(),
                "pit_box": hint.pit_box,
                "line_exact_errors": rep.line_calls.iter().filter_map(|c| c.exact_est.map(|e| e - c.exact_true)).collect::<Vec<_>>(),
                "said": rep.said,
                "finish_proven": rep.finish_proven,
                "after_last_stop": rep.after_last_stop,
            })
        });

    // Fin de course (0.60) : arrivée prouvée par l'enregistrement et tours annoncés aux 5 derniers passages.
    // Rien n'est jugé sans arrivée prouvée ; aucune sous-estimation tolérée sur une arrivée prouvée.
    let flag = (m.sim == apex_core::model::SimId::Lmu && m.kind == apex_core::model::SessionKind::Race).then(|| {
        let r = apex_core::ingest::lmu::decode(&std::fs::read(file).unwrap()).unwrap();
        let top = apex_core::analysis::strategy::is_top_class(m.sim, r.header.car_class.as_deref());
        let f = if r.laps.iter().any(|e| e.time_remain_s.is_some()) {
            let hint = svc.engineer_hint(m);
            apex_core::engineer_replay::replay(&r, hint.plan, hint.pit_loss_s).flag
        } else {
            apex_core::analysis::flag::review(&r.laps, &[], top, r.ticks.last().map(|k| k.et).unwrap_or(0.0))
        };
        if f.excluded.is_some() && !f.calls.is_empty() {
            rule.push(format!("{} drapeau : verdict rendu sans arrivée prouvée", file.display()));
        }
        if f.under > 0 {
            rule.push(format!("{} drapeau : {} sous-estimation(s) des tours restants aux derniers passages", file.display(), f.under));
        }
        println!(
            "BANC drapeau {} : {}",
            file.file_name().unwrap().to_string_lossy(),
            match &f.excluded {
                Some(e) => format!("non jugé ({e})"),
                None => format!("arrivée prouvée ; exacts {}, sous-estimés {}, surestimés {}, sans chiffre {}", f.exact, f.under, f.over, f.silent),
            }
        );
        json!({
            "excluded": f.excluded,
            "finish_et": f.finish.map(|x| x.et),
            "calls": f.calls.iter().map(|c| json!([c.before_finish, c.computed, c.actual, c.error])).collect::<Vec<_>>(),
        })
    });

    // Banc de stratégie (courses LMU) : options comparées sur la distance réellement courue, contre
    // ce qui a été fait (arrêts, temps au stand mesuré, énergie restante à l'arrivée).
    let options = (m.sim == apex_core::model::SimId::Lmu && m.kind == apex_core::model::SessionKind::Race)
        .then(|| apex_core::ingest::lmu::decode(&std::fs::read(file).unwrap()).unwrap())
        .and_then(|r| {
            let ex = apex_core::analysis::debrief::race_extras(&r);
            let laps = d.laps.iter().filter(|l| l.meta.lap_time_s.is_some()).count() as u32;
            let v = svc.race_strategy(m.sim, &m.track, m.track_config.as_deref(), &m.car, m.setup, Some(apex_core::analysis::strategy::RaceLength::Laps(laps)), 0.5, 0.0, &StrategyOverrides::default()).ok()?;
            let o = v.options?;
            let pick = |i: &usize| o.candidates.get(*i);
            let rec = match &o.verdict {
                apex_core::analysis::race_options::Verdict::Clear { best, .. } | apex_core::analysis::race_options::Verdict::Only { best } => pick(best),
                apex_core::analysis::race_options::Verdict::Equivalent { safest, .. } => pick(safest),
                apex_core::analysis::race_options::Verdict::Unknown { .. } => None,
            };
            let done_stops = ex.stops.iter().filter(|s| s.energy_out > s.energy_in + 2.0 || s.fuel_out_l > s.fuel_in_l + 1.0).count();
            let done_still: f64 = ex.stops.iter().map(|s| s.still_s).sum();
            let done_spare = ex.energy_finish.zip(ex.energy_per_lap).map(|(e, c)| e / c);
            if let Some(c) = rec {
                if c.pit_time_s.is_some() && c.saving > 0.0 {
                    rule.push(format!("{} : stratégie recommandée avec économie (coût non mesuré)", file.display()));
                }
            }
            println!(
                "BANC stratégie {} : fait {} arrêt(s), {:.1} s à l'arrêt, arrivée {} ; recommandé {:?}",
                file.file_name().unwrap().to_string_lossy(),
                done_stops,
                done_still,
                done_spare.map(|x| format!("{x:.2} tour")).unwrap_or("?".into()),
                rec.map(|c| (c.stops, c.pit_time_s, c.pit_time_sd_s, c.fills.clone()))
            );
            // Gain estimé en suivant la recommandation : énergie remise en trop (arrivée au-delà de la marge
            // visée de 0,5 tour) fois le temps de service mesuré par unité. Jamais présenté comme garanti.
            let rate = o.candidates.iter().find_map(|c| c.pit_time_s.map(|_| ())).and(Some(v.per_lap));
            let overfill_laps = done_spare.map(|x| (x - 0.5).max(0.0));
            let gain_s = match (overfill_laps, rate, o.pit_model) {
                (Some(x), Some(c), Some(p)) => Some(x * c * p.refill_s_per_unit),
                _ => None,
            };
            println!("BANC gain estimé {} : {:?} s (plein en trop {:?} tour)", file.file_name().unwrap().to_string_lossy(), gain_s, overfill_laps);
            Some(json!({
                "gain_s": gain_s,
                "verdict": o.verdict,
                "candidates": o.candidates.iter().map(|c| json!({ "stops": c.stops, "saving": c.saving, "laps": c.laps, "window": c.window, "fills": c.fills, "pit_s": c.pit_time_s, "pit_sd": c.pit_time_sd_s, "breakeven": c.breakeven_s_per_lap, "wear_left": c.wear_left_pct })).collect::<Vec<_>>(),
                "radio": o.radio,
                "done": { "stops": done_stops, "still_s": done_still, "spare_laps": done_spare },
            }))
        });

    // Mémoire d'essais setup (LMU) : changements entre séances, effets, file d'essais, setup recommandé.
    // Règle : un changement recommandé doit venir d'un essai à un seul réglage avec effet mesuré.
    let setup_memory = (m.sim == apex_core::model::SimId::Lmu).then(|| svc.setup_memory(id).unwrap()).map(|mm| {
        if let Some(r) = &mm.recommended {
            for (c, proof) in &r.changes {
                if !proof.contains("effet mesuré") {
                    rule.push(format!("{} : {} recommandé sans effet mesuré", file.display(), c.label));
                }
            }
        }
        for e in &mm.entries {
            println!("BANC setup {} : {} → {} {:?} ({} changement(s)) {}", file.file_name().unwrap().to_string_lossy(), e.from_session, e.to_session, e.status, e.changes.len(), e.text);
        }
        json!({
            "entries": mm.entries.iter().map(|e| json!({ "status": e.status, "changes": e.changes.len(), "effects": e.effects.iter().map(|x| json!([x.what, x.before, x.after, x.threshold, x.significant])).collect::<Vec<_>>() })).collect::<Vec<_>>(),
            "queue": mm.queue.iter().map(|q| json!([q.trial.label, q.trial.direction, q.trial.steps, q.repeats, q.sessions_measured, q.tried.is_some()])).collect::<Vec<_>>(),
            "skipped": mm.skipped,
            "recommended": mm.recommended.as_ref().map(|r| r.changes.len()),
            "consumption": mm.consumption.iter().map(|c| json!([c.1, c.2, c.3, c.4])).collect::<Vec<_>>(),
            "missing": mm.missing,
        })
    });

    let strategy = svc
        .race_strategy(m.sim, &m.track, m.track_config.as_deref(), &m.car, m.setup, None, 0.5, 0.5, &StrategyOverrides::default())
        .ok()
        .map(|v| json!({ "unit": v.unit, "per_lap": v.per_lap, "lap_time": v.lap_time_s, "laps": v.strategy.laps, "stops": v.strategy.stops, "stints": v.strategy.stints.iter().map(|s| (s.from_lap, s.to_lap, s.amount)).collect::<Vec<_>>() }));

    // Coach radio rejoué comme en direct (iRacing : le .ibt contient les lignes de télémétrie).
    let mut radio = vec![];
    if file.extension().is_some_and(|e| e == "ibt") {
        let (yaml, rows) = apex_core::ingest::ibt::ibt_live_rows(&std::fs::read(file).unwrap()).unwrap();
        let meta = LiveCoach::new(&yaml, None, vec![], None).0.session().clone();
        let (mut coach, hello) = LiveCoach::new(&yaml, svc.live_reference(&meta).unwrap(), vec![], None);
        radio.push(json!([0, "hello", hello.text]));
        let mut last_cue: Option<String> = None;
        for r in rows {
            if let Some(msg) = coach.push(r) {
                if msg.kind == CoachMessageKind::Beep {
                    continue;
                }
                if msg.kind == CoachMessageKind::Focus && msg.focus.is_some() && !has_digit(&msg.text) {
                    rule.push(format!("{} radio tour {} : « {} » sans chiffre", file.display(), msg.lap, msg.text));
                }
                // Une même consigne (mêmes mots, mêmes chiffres) n'est jamais répétée sans changement.
                let cue = msg.text.split("perdus. ").nth(1).map(str::to_string);
                if msg.kind == CoachMessageKind::Focus && cue.is_some() && cue == last_cue {
                    rule.push(format!("{} radio tour {} : consigne répétée sans changement « {} »", file.display(), msg.lap, msg.text));
                }
                if msg.kind == CoachMessageKind::Focus {
                    last_cue = cue;
                }
                radio.push(json!([msg.lap, msg.kind, msg.text]));
            }
        }
    }

    round(json!({
        "session": { "sim": m.sim, "track": m.track, "config": m.track_config, "car": m.car, "kind": m.kind, "setup": m.setup, "length_m": m.track_length_m },
        "laps": laps,
        "best": num(d.best_lap_id),
        "fastest": num(d.fastest_lap_id),
        "analysis_reference": num(reference),
        // Référence d'une autre séance : son temps (bibliothèque ou choix manuel).
        "analysis_reference_time": reference.filter(|r| num(Some(*r)).is_none()).and_then(|r| svc.lap_row(r).ok()).and_then(|l| l.meta.lap_time_s),
        // Bibliothèque de références : combinaisons dont cette séance porte la référence élue.
        "library": svc.references().unwrap().iter().filter(|e| e.reference.session_id == id).map(|e| json!({ "lap": e.reference.lap_number, "time": e.reference.lap_time_s, "conditions": e.reference.key.conditions, "setup": e.reference.key.setup })).collect::<Vec<_>>(),
        "theoretical_best_s": d.theoretical_best_s,
        "consistency": d.consistency,
        "off_tracks": d.off_tracks,
        "risk_headline": d.risk_headline,
        "risk": d.risk,
        "regularity": d.regularity,
        "attack": d.attack.iter().map(|a| json!([a.corner, a.kind, a.target, a.vs_usual, a.best_lap, a.text])).collect::<Vec<_>>(),
        // Pas d'iRating dans l'instantané (dépôt public).
        "race": d.race.as_ref().map(|r| json!({ "field": r.field_size, "start": r.start_position, "finish": r.finish_position, "incidents": r.incident_total, "pace": r.pace, "headline": r.headline, "insights": r.insights })),
        // Débrief de course : pertes mesurées, priorités (chiffres et textes).
        "debrief": d.debrief,
        "comparisons": comparisons,
        "ai_context": svc.ai_context(id).ok(),
        "strategy": strategy,
        "options": options,
        "setup_memory": setup_memory,
        "setup_diag": setup_diag,
        "engineer_replay": engineer,
        "flag": flag,
        "radio": radio,
        "lap_2": lap_id(2).is_some(),
    }))
}

#[test]
fn real_sessions_do_not_regress() {
    let Some(dir) = std::env::var_os("APEX_CORPUS_DIR") else {
        eprintln!("APEX_CORPUS_DIR non défini : test ignoré");
        return;
    };
    let update = std::env::var_os("APEX_UPDATE_SNAPSHOTS").is_some();
    let snaps = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("corpus");
    std::fs::create_dir_all(&snaps).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "gz")).collect();
    files.sort();
    assert!(!files.is_empty(), "corpus vide");

    // Une base pour tout le corpus, comme dans l'app : les séances d'un même circuit se nourrissent
    // (référence perso, carte de risque) ; l'ordre d'import est fixe (noms triés).
    let svc = AppService::open(&tmp.path().join("apex.db")).unwrap();
    let mut imported = vec![];
    for f in &files {
        let raw = unpack(f, tmp.path());
        let r = svc.import_paths(std::slice::from_ref(&raw)).remove(0);
        let id = match r.outcome {
            Some(InsertOutcome::Inserted(id)) | Some(InsertOutcome::Duplicate(id)) => id,
            None => panic!("{} : import en échec : {:?}", f.display(), r.error),
        };
        imported.push((f.clone(), raw, id));
    }

    let (mut failures, mut rule) = (vec![], vec![]);

    // Bibliothèque de références : une relecture complète ne change rien, et aucune référence élue
    // ne vient d'un tour invalide, perturbé ou incomplet.
    let before: Vec<i64> = svc.references().unwrap().iter().map(|e| e.reference.id).collect();
    let again = svc.refresh_references(None).unwrap();
    let after: Vec<i64> = svc.references().unwrap().iter().map(|e| e.reference.id).collect();
    if again.elected != 0 || again.retired != 0 || before != after {
        rule.push(format!("bibliothèque de références instable à la relecture : {again:?}"));
    }
    for e in svc.references().unwrap() {
        let r = &e.reference;
        let Some(lap) = e.lap_id.map(|id| svc.lap_row(id).unwrap()) else {
            rule.push(format!("référence {} / {} : tour introuvable", r.key.track, r.key.car));
            continue;
        };
        if !lap.clean || lap.meta.validity == apex_core::model::Validity::Invalid {
            rule.push(format!("référence {} / {} tirée d'un tour non propre (tour {})", r.key.track, r.key.car, r.lap_number));
        }
    }
    println!("bibliothèque : {} référence(s)", after.len());
    for (f, raw, id) in &imported {
        let name = f.file_name().unwrap().to_string_lossy().trim_end_matches(".gz").to_string();
        let got = snapshot(&svc, *id, raw, &mut rule);
        let path = snaps.join(format!("{name}.json"));
        // En CI, un fichier du corpus sans instantané est une erreur : il ne serait jamais vérifié.
        if !path.exists() && !update && std::env::var_os("CI").is_some() {
            println!("{name} : instantané manquant (APEX_UPDATE_SNAPSHOTS=1 en local, puis le joindre à la PR)");
            failures.push(name);
            continue;
        }
        if update || !path.exists() {
            std::fs::write(&path, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
            println!("{name} : instantané écrit");
            continue;
        }
        let want: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut out = vec![];
        diff("", &want, &got, &mut out);
        if out.is_empty() {
            println!("{name} : identique");
        } else {
            println!("{name} : {} écart(s)", out.len());
            for l in out.iter().take(40) {
                println!("  {l}");
            }
            failures.push(name);
        }
    }
    for r in &rule {
        println!("RÈGLE {r}");
    }
    assert!(failures.is_empty(), "écarts sur données réelles : {failures:?} (voir la sortie ; changement voulu : APEX_UPDATE_SNAPSHOTS=1)");
    assert!(rule.is_empty(), "{} conseil(s) sans chiffre mesuré", rule.len());
}

/// Contre-audit 0.60.1, sur la vraie course de Monza (18 nov., 20:10) : le rejeu ne dépend pas de ce qui
/// suit l'arrivée (tour de décélération ajouté : mêmes vérités, mêmes verdicts), ne juge rien sur une fin
/// tronquée, et ne lit pas le futur pour prévoir (même course coupée au tour 20 : mêmes calculs avant).
#[test]
fn replay_ignores_what_follows_the_flag_and_never_reads_ahead() {
    let Some(dir) = std::env::var_os("APEX_CORPUS_DIR") else {
        eprintln!("APEX_CORPUS_DIR non défini : test ignoré");
        return;
    };
    let src = Path::new(&dir).join("lmu_Autodromo_Nazionale_Monza_2026-11-18_20-10-36_race10.apexlmu.gz");
    if !src.exists() {
        eprintln!("course de Monza 20:10 absente du corpus : test ignoré");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let r = apex_core::ingest::lmu::decode(&std::fs::read(unpack(&src, tmp.path())).unwrap()).unwrap();
    let plan = apex_core::race_engineer::EngineerPlan::default();
    let loss = Some(55.554565f32);
    let full = apex_core::engineer_replay::replay(&r, plan, loss);
    assert!(full.finish_proven && full.flag.finish.is_some());

    // Tour de décélération : copie du dernier tour couru, décalée après l'arrivée, avec son passage.
    let last_lap = r.ticks.last().unwrap().lap - 1;
    let lap: Vec<_> = r.ticks.iter().filter(|k| k.lap == last_lap).copied().collect();
    let shift = r.ticks.last().unwrap().et - lap[0].et + 0.05;
    let mut cool = r.clone();
    cool.ticks.extend(lap.iter().map(|k| {
        let mut k = *k;
        k.et += shift;
        k.lap += 1;
        k.speed *= 0.6;
        k
    }));
    let mut end = *cool.ticks.last().unwrap();
    end.et += 0.05;
    end.lap += 1;
    cool.ticks.push(end);
    let (a0, a1) = (lap[0].et, lap.last().unwrap().et);
    let extra: Vec<_> = r.anchors.iter().filter(|a| a.et >= a0 && a.et <= a1).map(|a| apex_core::ingest::lmu::Anchor { et: a.et + shift, lap_dist: a.lap_dist, total_laps: a.total_laps + 1 }).collect();
    cool.anchors.extend(extra);
    let mut ev = *r.laps.last().unwrap();
    ev.et = end.et + 0.1;
    ev.total_laps += 1;
    ev.time_remain_s = ev.time_remain_s.map(|t| t - (end.et + 0.1 - r.laps.last().unwrap().et));
    cool.laps.push(ev);
    let c = apex_core::engineer_replay::replay(&cool, plan, loss);
    assert_eq!(c.flag, full.flag, "le tour de décélération change le verdict de fin de course");
    assert_eq!(c.stops, full.stops, "le tour de décélération change le jugement du plein");
    assert_eq!(c.line_calls, full.line_calls, "le tour de décélération change les tours réels");
    assert_eq!(c.laps, full.laps);

    // Fin tronquée 30 s avant l'arrivée : rien n'est jugé.
    let f_et = full.flag.finish.unwrap().et;
    let mut cut = r.clone();
    cut.ticks.retain(|k| k.et < f_et - 30.0);
    cut.anchors.retain(|a| a.et < f_et - 30.0);
    cut.laps.retain(|e| e.et < f_et - 30.0);
    let t = apex_core::engineer_replay::replay(&cut, plan, loss);
    assert!(!t.finish_proven && t.flag.excluded.is_some() && t.flag.calls.is_empty());
    assert!(t.missing.iter().any(|m| m.contains("Arrivée non prouvée")));

    // Même course coupée au passage du tour 20 : ce qu'il calcule et dit avant est identique.
    let cut_et = r.laps.iter().find(|e| e.total_laps == 20).unwrap().et + 1.0;
    let mut early = r.clone();
    early.ticks.retain(|k| k.et < cut_et);
    early.anchors.retain(|a| a.et < cut_et);
    early.laps.retain(|e| e.et < cut_et);
    let e = apex_core::engineer_replay::replay(&early, plan, loss);
    let calc = |v: &[apex_core::engineer_replay::LineCall]| v.iter().map(|c| (c.lap, c.laps_left, c.exact_est, c.fill)).collect::<Vec<_>>();
    let n = e.line_calls.len();
    assert!(n >= 15, "{n} passages avant le tour 20");
    assert_eq!(calc(&e.line_calls), calc(&full.line_calls[..n]), "un calcul avant le tour 20 dépend de la suite de la course");
    let said_before: Vec<_> = full.said.iter().filter(|(l, _)| *l < 20).cloned().collect();
    assert_eq!(e.said.iter().filter(|(l, _)| *l < 20).cloned().collect::<Vec<_>>(), said_before);
}

/// Contre-audit 0.60.2 (Monza 20:10 réelle) : (A) un roulage après le drapeau qui consomme encore ne
/// change ni le niveau à l'arrivée ni le jugement du plein ; (B) un second ravitaillement n'est jamais
/// compté dans le relais du premier : un arrêt suivi d'un autre plein n'est pas jugé à l'arrivée.
#[test]
fn fuel_verdict_stops_at_the_flag_and_at_the_next_refuel() {
    let Some(dir) = std::env::var_os("APEX_CORPUS_DIR") else {
        eprintln!("APEX_CORPUS_DIR non défini : test ignoré");
        return;
    };
    let src = Path::new(&dir).join("lmu_Autodromo_Nazionale_Monza_2026-11-18_20-10-36_race10.apexlmu.gz");
    if !src.exists() {
        eprintln!("course de Monza 20:10 absente du corpus : test ignoré");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let r = apex_core::ingest::lmu::decode(&std::fs::read(unpack(&src, tmp.path())).unwrap()).unwrap();
    let plan = apex_core::race_engineer::EngineerPlan::default();
    let loss = Some(55.554565f32);
    let full = apex_core::engineer_replay::replay(&r, plan, loss);
    assert_eq!(full.stops.len(), 1);

    // (A) 60 s de roulage hors stands après le dernier échantillon, en consommant jusqu'à 1 % sous le niveau
    // de l'arrivée (même course, même drapeau).
    let mut after = r.clone();
    let last = *r.ticks.last().unwrap();
    for i in 1..=600 {
        let mut k = last;
        k.et += 0.1 * i as f64;
        k.energy = (full.finish_level - 1.0 * i as f32 / 600.0).max(0.0);
        k.fuel = (last.fuel - 0.5 * i as f32 / 600.0).max(0.0);
        k.pit = false;
        after.ticks.push(k);
    }
    let a = apex_core::engineer_replay::replay(&after, plan, loss);
    assert_eq!(a.finish_level, full.finish_level, "le roulage après le drapeau change le niveau à l'arrivée");
    assert_eq!(a.stops, full.stops, "le roulage après le drapeau change le jugement du plein");

    // (B) Second ravitaillement fabriqué au tour 30 : 20 s dans les stands, +10 % d'énergie ensuite.
    let mut two = r.clone();
    let t30 = two.ticks.iter().position(|k| k.lap == 30).unwrap() + 50;
    for (i, k) in two.ticks.iter_mut().enumerate().skip(t30) {
        if i < t30 + 200 {
            k.pit = true;
        }
        if i >= t30 + 100 {
            k.energy += 10.0;
            k.fuel += 7.0;
        }
    }
    let b = apex_core::engineer_replay::replay(&two, plan, loss);
    assert_eq!(b.stops.len(), 2);
    assert!(!b.stops[0].evaluable, "un arrêt suivi d'un autre plein est jugé jusqu'à l'arrivée");
    assert!(b.stops[1].evaluable);
    assert!(full.stops[0].evaluable);
    // Une seule porte pour juger un plein (contre-audit 0.60.2) : arrivée prouvée et relais sans autre plein.
    assert_eq!(full.judged_stops().count(), 1);
    assert_eq!(b.judged_stops().map(|s| s.lap).collect::<Vec<_>>(), vec![b.stops[1].lap]);

    // (C) Relais intermédiaire : seul le volume du plein suivant change (+25 % au lieu de +10 %) ; distance,
    // énergie consommée et consommation du premier relais restent identiques.
    let mut more = r.clone();
    for (i, k) in more.ticks.iter_mut().enumerate().skip(t30) {
        if i < t30 + 200 {
            k.pit = true;
        }
        if i >= t30 + 100 {
            k.energy += 25.0;
            k.fuel += 17.5;
        }
    }
    let c = apex_core::engineer_replay::replay(&more, plan, loss);
    assert_eq!(c.stops.len(), 2);
    let (x, y) = (&b.stops[0], &c.stops[0]);
    assert_eq!((x.laps_true, x.used_after, x.per_lap_true, x.needed), (y.laps_true, y.used_after, y.per_lap_true, y.needed), "le volume du plein suivant change le relais intermédiaire");
    assert!(!y.evaluable);
}
