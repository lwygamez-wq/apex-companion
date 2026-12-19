//! Thread de surveillance : processus des simulateurs, source live, import auto.
//! Cadence 2 s (≈0 % CPU) : la détection de processus n'a pas besoin de plus.

use apex_core::connectors::{LiveSnapshot, LiveSource};
use apex_core::detect::{MonitorState, Observation, ProcessScanner, SessionMonitor};
use apex_core::live_coach::{session_meta_from_yaml, CoachMessage, LiveCoach};
use apex_core::model::SessionKind;
use apex_core::model::SimId;
use apex_core::service::AppService;
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
pub struct StatusPayload {
    pub state: MonitorState,
    pub label: String,
    pub running: Vec<SimId>,
    pub live: Option<LiveSnapshot>,
    pub importing: Option<String>,
    pub last_auto_import: Option<String>,
    /// Derniers messages radio du coach en direct (le plus récent en dernier).
    pub coach: Vec<CoachMessage>,
    /// Radio coupée par la commande vocale « silence ».
    pub muted: bool,
    /// Réponses prêtes pour les commandes « répète », « point » et « plan ».
    pub coach_repeat: Option<String>,
    pub coach_point: Option<String>,
    pub coach_plan: Option<String>,
    pub coach_fuel: Option<String>,
    pub coach_strategy: Option<String>,
    /// Relais en cours (énergie virtuelle ou carburant), pour l'écran « Au volant ».
    pub fuel_live: Option<apex_core::live_coach::LiveFuel>,
}

/// Message radio envoyé à l'interface, qui le prononce si `speak`.
#[derive(Debug, Clone, Serialize)]
pub struct CoachEvent {
    pub message: CoachMessage,
    pub speak: bool,
    /// Texte prononcé s'il diffère du message (ingénieur et coach au même passage de ligne : un seul
    /// message vocal, sinon le second couperait le premier).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub say: Option<String>,
}

impl Default for StatusPayload {
    fn default() -> Self {
        Self {
            label: MonitorState::NoSimulator.label_fr().into(),
            state: MonitorState::NoSimulator,
            running: vec![],
            live: None,
            importing: None,
            last_auto_import: None,
            coach: vec![],
            muted: false,
            coach_repeat: None,
            coach_point: None,
            coach_plan: None,
            coach_fuel: None,
            coach_strategy: None,
            fuel_live: None,
        }
    }
}

/// Diffuse un message du coach (journal, état, voix). Radio coupée : seuls les messages
/// demandés (réponses aux commandes vocales) sont prononcés.
pub(crate) fn radio(app: &AppHandle, status: &Arc<Mutex<StatusPayload>>, message: CoachMessage, speak: bool) {
    radio_say(app, status, message, speak, None);
}

pub(crate) fn radio_say(app: &AppHandle, status: &Arc<Mutex<StatusPayload>>, message: CoachMessage, speak: bool, say: Option<String>) {
    log::info!("coach : {}", message.text);
    let muted = status.lock().map(|s| s.muted).unwrap_or(false);
    let speak = speak && (!muted || message.kind == apex_core::live_coach::CoachMessageKind::Reply);
    if let Ok(mut s) = status.lock() {
        s.coach.push(message.clone());
        let n = s.coach.len();
        if n > 12 {
            s.coach.drain(..n - 12);
        }
    }
    let _ = app.emit("apex://coach", CoachEvent { message, speak, say });
}

/// Remet un drapeau à `false` à la fin du fil, y compris en cas de panique.
struct ClearOnDrop(Arc<std::sync::atomic::AtomicBool>);

impl Drop for ClearOnDrop {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

pub fn set_importing(status: &Arc<Mutex<StatusPayload>>, v: Option<String>) {
    if let Ok(mut s) = status.lock() {
        s.importing = v;
    }
}

pub fn spawn(app: AppHandle, svc: Arc<AppService>, status: Arc<Mutex<StatusPayload>>) {
    let r = std::thread::Builder::new().name("apex-monitor".into()).spawn(move || {
        let mut scanner = ProcessScanner::default();
        let mut monitor = SessionMonitor::default();
        let mut live: Option<(SimId, Box<dyn LiveSource>)> = None;
        let mut last_snap: Option<LiveSnapshot> = None;
        // Dernière erreur d'ouverture de source live signalée (pour ne pas la répéter toutes les 2 s).
        let mut live_error: Option<String> = None;
        // Dernière description de séance reçue : permet de lancer le coach en cours de séance (activé
        // après coup), la source ne la renvoyant qu'à un changement de séance.
        let mut last_yaml: Option<String> = None;
        // Une seule tentative par description (le YAML iRacing est long : pas d'analyse à chaque échantillon).
        let mut yaml_fresh = false;
        // Envoi local vers le plugin SimHub (LEDs du volant), créé à la demande.
        let mut led: Option<apex_core::led::LedSender> = None;
        let mut fuel_tick = std::time::Instant::now();
        // Plan de l'ingénieur relu toutes les 3 s : un plan choisi dans le calculateur pendant la séance est suivi.
        let mut plan_tick = std::time::Instant::now();
        // Coach en direct : (circuit|configuration|voiture, coach).
        let mut coach: Option<(String, LiveCoach)> = None;
        // Synchro du dossier : immédiate au démarrage (rattrapage), puis toutes les 15 s.
        let next_sync = Arc::new(Mutex::new(Instant::now()));
        let syncing = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // Sessions décodées par une ancienne version : recalculées depuis leurs fichiers .ibt.
        // En arrière-plan : après une mise à jour, recalculer des centaines de fichiers prend des minutes,
        // pendant lesquelles la lecture live (et l'enregistrement LMU) doit déjà tourner.
        {
            let (svc, app) = (svc.clone(), app.clone());
            std::thread::spawn(move || {
                match svc.reprocess_outdated() {
                    Ok(n) if n > 0 => {
                        log::info!("{n} session(s) recalculée(s) avec le nouveau décodeur");
                        let _ = app.emit("apex://sessions-changed", ());
                    }
                    Ok(_) => {}
                    Err(e) => log::warn!("recalcul des sessions : {e}"),
                }
                // Télémétrie écrite par LMU lui-même : inventaire en lecture seule (verdict dans le journal).
                if let Some(r) = svc.probe_game_telemetry() {
                    log::info!("sonde télémétrie du jeu : {} fichier(s) ; {}", r.files.len(), r.verdict);
                }
                // Bibliothèque de références : rattrapage de toute la base (après le recalcul, qui change les tours).
                match svc.refresh_references(None) {
                    Ok(r) => log::info!("références : {} combinaison(s), {} élue(s), {} écartée(s), {} retirée(s)", r.combos, r.elected, r.rejected, r.retired),
                    Err(e) => log::warn!("bibliothèque de références : {e}"),
                }
            });
        }
        // Recherche Garage 61 pour toutes les sessions déjà roulées : au plus une fois par jour.
        let mut next_g61_check = Instant::now() + Duration::from_secs(20);
        loop {
            let settings = svc.settings();
            if Instant::now() >= next_g61_check {
                next_g61_check = Instant::now() + Duration::from_secs(3600);
                // Garage 61, dans un seul fil pour ne pas dépasser la limite de débit de l'API gratuite :
                // 1) tes sessions envoyées sur Garage 61 mais absentes d'Apex (fichier .ibt effacé avant import),
                //    récupérées au plus une fois par jour et dès le premier lancement ;
                // 2) recherche de références pour toutes les sessions déjà roulées, au plus une fois par jour.
                let enabled = settings.garage61_auto && settings.garage61_token.as_deref().is_some_and(|t| !t.trim().is_empty());
                let (recover, refs) = (enabled && svc.garage61_recover_due(24), enabled && svc.garage61_full_scan_due(24));
                if recover || refs {
                    let (svc2, app2, status2) = (svc.clone(), app.clone(), status.clone());
                    std::thread::spawn(move || {
                        let say = |msg: String| {
                            log::info!("{msg}");
                            if let Ok(mut s) = status2.lock() {
                                s.last_auto_import = Some(msg);
                            }
                            let _ = app2.emit("apex://sessions-changed", ());
                        };
                        if recover {
                            say(match svc2.recover_garage61_sessions(30) {
                                Ok(r) if r.sessions > 0 => format!("Garage 61 : {} session(s) récupérée(s) ({} tours)", r.sessions, r.laps),
                                Ok(r) => format!("Garage 61 : aucune session à récupérer ({})", r.messages.join(" ; ")),
                                Err(e) => format!("Garage 61, récupération : {e}"),
                            });
                        }
                        if refs {
                            say(match svc2.find_garage61_references_all() {
                                Ok(v) => format!("Garage 61 : {}", v.join(" ; ")),
                                Err(e) => format!("Garage 61 : {e}"),
                            });
                        }
                    });
                }
            }
            let running = scanner.running(svc.connectors());

            // Source live : ouverte à la demande, fermée si le jeu disparaît. Le Mans Ultimate n'écrit
            // pas de fichier de télémétrie : sa source sert aussi à enregistrer les séances, elle reste
            // ouverte même sans coach tant que la synchro automatique est active.
            let wanted = |sim: SimId| settings.live_enabled || (sim == SimId::Lmu && settings.auto_import);
            // Coach coupé dans les réglages : il se tait tout de suite, même si la source reste ouverte (LMU).
            if !settings.live_enabled {
                if coach.take().is_some() {
                    yaml_fresh = true;
                }
            } else if coach.is_none() && last_yaml.is_some() && !yaml_fresh {
                // Coach (ré)activé en cours de séance : on retente avec la dernière description reçue.
                yaml_fresh = true;
            }
            if live.as_ref().is_some_and(|(sim, _)| !running.contains(sim) || !wanted(*sim)) {
                live = None;
                last_snap = None;
                last_yaml = None;
                coach = None;
            }
            if live.is_none() {
                for sim in running.iter().filter(|s| wanted(**s)) {
                    if let Some(c) = svc.connectors().iter().find(|c| c.id() == *sim) {
                        match c.open_live(&svc.connector_config(*sim)) {
                            Ok(src) => {
                                log::info!("source live ouverte : {}", sim.display_name());
                                live_error = None;
                                live = Some((*sim, src));
                                break;
                            }
                            // Jeu lancé mais lecture impossible (LMU sans « Enable Plugins ») : dit une fois,
                            // sinon rien n'est enregistré sans que le pilote sache pourquoi.
                            Err(e) => {
                                let msg = format!("{} : {e}", sim.display_name());
                                if live_error.as_deref() != Some(msg.as_str()) {
                                    log::warn!("{msg}");
                                    if *sim == SimId::Lmu {
                                        if let Ok(mut st) = status.lock() {
                                            st.last_auto_import = Some(msg.clone());
                                        }
                                    }
                                    live_error = Some(msg);
                                }
                            }
                        }
                    }
                }
            }
            let mut live_obs = vec![];
            // Lecture continue (~60 Hz) pendant ~0,9 s : le coach a besoin de chaque échantillon pour
            // reconstituer le tour ; le reste de la boucle (processus, synchro) garde sa cadence.
            let polled = live.as_mut().map(|(sim, src)| {
                let until = Instant::now() + Duration::from_millis(900);
                let mut latest: Result<Option<LiveSnapshot>, apex_core::connectors::ConnectorError> = Ok(None);
                while Instant::now() < until {
                    match src.poll(20) {
                        Ok(Some(snap)) => {
                            if let Some(y) = &snap.session_info {
                                last_yaml = Some(y.clone());
                                yaml_fresh = true;
                            }
                            let pending = if yaml_fresh && settings.live_enabled { last_yaml.as_ref() } else { None };
                            if pending.is_some() {
                                yaml_fresh = false;
                            }
                            if let Some(yaml) = pending {
                                let meta = session_meta_from_yaml(yaml);
                                let key = format!("{}|{}|{}|{:?}", meta.track, meta.track_config.clone().unwrap_or_default(), meta.car, meta.setup);
                                if coach.as_ref().is_none_or(|(k, _)| *k != key) && meta.track != "Circuit inconnu" {
                                    let reference = svc.live_reference(&meta).unwrap_or_else(|e| {
                                        log::warn!("référence du coach : {e}");
                                        None
                                    });
                                    let plan = svc.live_plan(&meta);
                                    let (mut c, hello) = LiveCoach::new(yaml, reference, svc.user_corner_names(&meta), plan);
                                    let hint = svc.engineer_hint(&meta);
                                    c.set_engineer(hint.plan, hint.unit.zip(hint.per_lap), hint.fuel_ratio);
                                    c.set_race_context(hint.top_class, hint.pit_loss_s);
                                    c.set_pit_box(&hint.pit_box);
                                    match hint.pit_box.learned {
                                        Some(b) => log::info!("ingénieur : box appris à {:.3} du tour, {} la ligne ({} courses)", b.pos, if b.after_line { "après" } else { "avant" }, hint.pit_box.sessions),
                                        None => log::info!("ingénieur : box non appris ({}), niveau de ligne provisoire", hint.pit_box.reason.as_deref().unwrap_or("?")),
                                    }
                                    c.set_race_plan(hint.options_radio);
                                    if let Ok(mut s) = status.lock() {
                                        s.coach_plan = Some(c.plan_text());
                                        s.coach_repeat = None;
                                        s.coach_point = None;
                                        s.coach_fuel = None;
                                        s.coach_strategy = None;
                                        s.fuel_live = None;
                                    }
                                    coach = Some((key, c));
                                    radio(&app, &status, hello, settings.coach_audio);
                                }
                            }
                            // LEDs du volant : repère de freinage envoyé au plugin SimHub à chaque échantillon.
                            if settings.led_cues {
                                if let (Some(row), Some((_, c))) = (snap.channels.as_ref(), coach.as_mut()) {
                                    if led.as_ref().is_none_or(|l| l.port() != settings.led_port) {
                                        led = apex_core::led::LedSender::new(settings.led_port).ok();
                                    }
                                    if let Some(l) = &led {
                                        l.send(&c.led_cue(row));
                                    }
                                }
                            }
                            // Coach : une panique imprévue l'arrête (journal), sans tuer la surveillance.
                            let pushed = match (snap.channels, coach.as_mut()) {
                                (Some(row), Some((_, c))) => match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| c.push(row))) {
                                    Ok(m) => m,
                                    Err(_) => {
                                        log::error!("coach en direct arrêté après une erreur interne");
                                        coach = None;
                                        None
                                    }
                                },
                                _ => None,
                            };
                            // Relais en cours : mis à jour une fois par seconde environ.
                            if let Some((_, c)) = coach.as_mut() {
                                if fuel_tick.elapsed() >= std::time::Duration::from_millis(900) {
                                    fuel_tick = std::time::Instant::now();
                                    let f = c.fuel_snapshot();
                                    let st = c.strategy_text();
                                    if let Ok(mut s) = status.lock() {
                                        s.fuel_live = f;
                                        s.coach_strategy = Some(st);
                                    }
                                }
                                if plan_tick.elapsed() >= std::time::Duration::from_secs(3) {
                                    plan_tick = std::time::Instant::now();
                                    let plan = svc.engineer_plan(c.session());
                                    c.set_engineer_plan(plan);
                                }
                            }
                            if let (Some(m), Some((_, c))) = (pushed, coach.as_mut()) {
                                {
                                    let kind = c.current_kind();
                                    // Bips de freinage : un son, pas un message (ni journal ni voix).
                                    if m.kind == apex_core::live_coach::CoachMessageKind::Beep {
                                        let muted = status.lock().map(|s| s.muted).unwrap_or(false);
                                        let quiet = (kind == SessionKind::Race && !settings.coach_in_race) || kind == SessionKind::Qualifying;
                                        if settings.coach_brake_beeps && settings.coach_audio && !muted && !quiet {
                                            let _ = app.emit("apex://beep", m.text == "long");
                                        }
                                        latest = Ok(Some(snap));
                                        continue;
                                    }
                                    // Course (si désactivé) et qualification : silence radio, les messages restent affichés.
                                    let mute = (kind == SessionKind::Race && !settings.coach_in_race) || kind == SessionKind::Qualifying;
                                    let callout_off = m.kind == apex_core::live_coach::CoachMessageKind::Callout && !settings.coach_callouts;
                                    if let Ok(mut s) = status.lock() {
                                        s.coach_repeat = Some(c.repeat_text());
                                        s.coach_point = Some(c.status_text());
                                        s.coach_fuel = Some(c.fuel_text());
                                    }
                                    // Ingénieur de course : au même passage de ligne, prononcé avant le coaching
                                    // (un seul message vocal), même quand le coaching est coupé en course.
                                    let eng = c.take_engineer();
                                    let eng_speak = settings.coach_audio && settings.engineer_calls && kind == SessionKind::Race;
                                    let lap_speak = settings.coach_audio && !mute && !callout_off;
                                    match eng {
                                        Some(e) => {
                                            if !callout_off {
                                                radio(&app, &status, m.clone(), lap_speak && !eng_speak);
                                            }
                                            let say = (eng_speak && lap_speak).then(|| format!("{} {}", e.text, m.text));
                                            radio_say(&app, &status, e, eng_speak, say);
                                        }
                                        None if !callout_off => radio(&app, &status, m, lap_speak),
                                        None => {}
                                    }
                                }
                            }
                            latest = Ok(Some(snap));
                        }
                        // Pas de donnée neuve : courte pause (évite une boucle active si l'événement iRacing est absent).
                        Ok(None) => std::thread::sleep(Duration::from_millis(4)),
                        Err(e) => {
                            latest = Err(e);
                            break;
                        }
                    }
                }
                (*sim, latest)
            });
            match polled {
                Some((sim, Ok(snap))) => {
                    if snap.is_some() {
                        last_snap = snap;
                    }
                    if let Some(s) = &last_snap {
                        live_obs.push((sim, s.connected && s.on_track));
                    }
                }
                Some((_, Err(e))) => {
                    log::warn!("source live perdue : {e}");
                    live = None;
                    last_snap = None;
                    coach = None;
                }
                None => {}
            }

            // Plus de coach (jeu fermé, source perdue) : plus de relais affiché.
            if coach.is_none() {
                if let Ok(mut s) = status.lock() {
                    s.fuel_live = None;
                }
            }
            let importing = status.lock().ok().and_then(|s| s.importing.clone());

            let state = monitor.step(&Observation { running: running.clone(), live: live_obs, importing }).clone();

            // Synchro automatique du dossier de télémétrie iRacing, indépendante de la lecture live :
            // un .ibt est importé dès qu'il n'a plus bougé depuis 20 s (iRacing a fini de l'écrire).
            // Copie de garde des .ibt dès leur apparition : un autre logiciel (agent Garage 61 réglé pour
            // supprimer après envoi) peut les effacer quelques secondes après la fin de la session.
            if settings.auto_import {
                match svc.guard_iracing_files() {
                    Ok(n) if n > 0 => log::info!("{n} fichier(s) de télémétrie mis sous garde"),
                    Ok(_) => {}
                    Err(e) => log::debug!("garde : {e}"),
                }
            }
            // Synchro des dossiers dans son propre fil : un import de plusieurs secondes (gros .ibt,
            // copie mobile) ne doit pas interrompre la lecture live ni le coach.
            let due = Instant::now() >= *next_sync.lock().unwrap_or_else(|p| p.into_inner());
            if settings.auto_import && due && !syncing.swap(true, std::sync::atomic::Ordering::SeqCst) {
                *next_sync.lock().unwrap_or_else(|p| p.into_inner()) = Instant::now() + Duration::from_secs(15);
                let (svc, app, status, syncing, next_sync, settings) = (svc.clone(), app.clone(), status.clone(), syncing.clone(), next_sync.clone(), settings.clone());
                std::thread::spawn(move || {
                    // Remis à zéro même si l'import panique : la synchro ne doit pas rester bloquée.
                    let _done = ClearOnDrop(syncing);
                    let mut auto_msg: Option<String> = None;
                    // Séances Le Mans Ultimate enregistrées par Apex.
                    match svc.sync_lmu_folder(Duration::from_secs(3)) {
                        Ok(r) if r.imported > 0 || !r.errors.is_empty() => {
                            let mut m = format!("Le Mans Ultimate : {} séance(s) importée(s)", r.imported);
                            if !r.errors.is_empty() {
                                m += &format!(", erreurs : {}", r.errors.join(" ; "));
                                log::warn!("synchro LMU : {}", r.errors.join(" ; "));
                            }
                            auto_msg = Some(m);
                            let _ = app.emit("apex://sessions-changed", ());
                        }
                        Ok(_) => {}
                        Err(e) => log::debug!("synchro LMU : {e}"),
                    }
                    // Tours Garage 61 téléchargés depuis le site : importés comme références.
                    if settings.watch_downloads {
                        match svc.sync_downloads() {
                            Ok(v) if !v.is_empty() => {
                                let msgs: Vec<String> = v
                                    .iter()
                                    .map(|r| match &r.result {
                                        Ok(x) => format!("référence {} ({}) importée", x.driver, apex_core::service::fmt_lap(x.lap_time_s)),
                                        Err(e) => format!("{} : {e}", r.file),
                                    })
                                    .collect();
                                auto_msg = Some(msgs.join(" ; "));
                                let _ = app.emit("apex://sessions-changed", ());
                            }
                            Ok(_) => {}
                            Err(e) => log::debug!("téléchargements : {e}"),
                        }
                    }
                    match svc.sync_iracing_folder(Duration::from_secs(20)) {
                        Ok(r) if r.imported > 0 || !r.errors.is_empty() => {
                            // Nouvelle session : recherche d'une référence plus rapide sur Garage 61, en arrière-plan.
                            if settings.garage61_auto && settings.garage61_token.as_deref().is_some_and(|t| !t.trim().is_empty()) {
                                let (svc2, app2, status2, ids) = (svc.clone(), app.clone(), status.clone(), r.new_sessions.clone());
                                std::thread::spawn(move || {
                                    for id in ids {
                                        let msg = match svc2.find_garage61_reference(id) {
                                            Ok(m) => m,
                                            Err(e) => format!("Garage 61 : {e}"),
                                        };
                                        log::info!("{msg}");
                                        if let Ok(mut s) = status2.lock() {
                                            s.last_auto_import = Some(msg);
                                        }
                                        let _ = app2.emit("apex://sessions-changed", ());
                                    }
                                });
                            }
                            let mut m = format!("{} session(s) importée(s) automatiquement", r.imported);
                            if !r.errors.is_empty() {
                                m += &format!(", {} fichier(s) illisible(s) : {}", r.errors.len(), r.errors.join(" ; "));
                                log::warn!("synchro : {}", r.errors.join(" ; "));
                            }
                            auto_msg = Some(m);
                            let _ = app.emit("apex://sessions-changed", ());
                        }
                        Ok(_) => {}
                        // Dossier absent (iRacing pas installé ou chemin non réglé) : on réessaie plus tard, sans bruit.
                        Err(e) => {
                            log::debug!("synchro : {e}");
                            *next_sync.lock().unwrap_or_else(|p| p.into_inner()) = Instant::now() + Duration::from_secs(60);
                        }
                    }
                    if let Some(m) = auto_msg {
                        if let Ok(mut st) = status.lock() {
                            st.last_auto_import = Some(m);
                        }
                    }
                });
            }

            let payload = {
                let mut s = status.lock().unwrap_or_else(|p| p.into_inner());
                s.label = state.label_fr().into();
                s.state = state;
                s.running = running;
                s.live = last_snap.clone();
                s.clone()
            };
            let _ = app.emit("apex://status", payload);
            // Avec une source live, la lecture continue ci-dessus occupe déjà ~0,9 s par tour de boucle.
            std::thread::sleep(Duration::from_millis(if live.is_some() { 20 } else { 2000 }));
        }
    });
    if let Err(e) = r {
        log::error!("impossible de lancer le thread de surveillance : {e}");
    }
}
