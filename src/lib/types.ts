// Miroir TypeScript des types sérialisés par apex-core (serde). Toute évolution
// côté Rust doit être répercutée ici : ce fichier est le contrat IPC.

export type SimId = "iracing" | "lmu" | "assetto_corsa" | "ac_evo" | "acc" | "demo";
export type SessionKind = "practice" | "qualifying" | "race" | "hotlap" | "private_testing" | "unknown";
export type LapKind = "out_lap" | "flying" | "in_lap" | "incomplete";
export type Validity = "valid" | "invalid" | "unknown";
export type Support = "implemented" | "unverified" | "planned" | "unavailable";
export type Priority = "critical" | "important" | "improvement" | "info";
export type Confidence = "low" | "medium" | "high";

export interface Weather {
  air_temp_c: number | null;
  track_temp_c: number | null;
  description: string | null;
  wet: boolean | null;
}

export interface SessionMeta {
  sim: SimId;
  track: string;
  track_config: string | null;
  track_length_m: number | null;
  car: string;
  kind: SessionKind;
  started_at_unix: number;
  weather: Weather;
  source_fingerprint: string;
  source_path: string | null;
  /** Setup imposé (fixed) ou libre (open) ; null : inconnu. */
  setup?: SetupType | null;
}

export type SetupType = "fixed" | "open";

export interface SessionSummary {
  id: number;
  sim: SimId;
  sim_name: string;
  track: string;
  track_config: string | null;
  car: string;
  kind: SessionKind;
  started_at_unix: number;
  weather: Weather;
  lap_count: number;
  clean_lap_count: number;
  best_lap_s: number | null;
  mean_clean_s: number | null;
  stddev_clean_s: number | null;
  incident_laps: number;
  fuel_per_lap_l: number | null;
  /** Pilote d'un tour de référence externe (Garage 61…) ; null pour tes sessions. */
  external_driver: string | null;
  setup: SetupType | null;
}

export interface LapFlags {
  off_track: boolean;
  incident: boolean;
  pit: boolean;
  yellow_flag: boolean;
  discontinuity: boolean;
}

export interface LapRow {
  id: number;
  session_id: number;
  is_reference: boolean;
  clean: boolean;
  number: number;
  kind: LapKind;
  lap_time_s: number | null;
  sector_times_s: number[];
  flags: LapFlags;
  validity: Validity;
  validity_source: "sim_reported" | "derived";
  fuel_start_l: number | null;
  fuel_used_l: number | null;
  /** Énergie virtuelle consommée sur le tour (%, LMU Hypercar / LMGT3). */
  energy_used_pct?: number | null;
  /** Usure des pneus sur le tour (points de %), AvG, AvD, ArG, ArD (LMU). */
  tyre_wear_pct?: [number, number, number, number] | null;
}

export interface Consistency {
  clean_laps: number;
  mean_s: number;
  stddev_s: number;
  cv_percent: number;
}

export type RaceLength = { kind: "laps"; value: number } | { kind: "minutes"; value: number };

/** Ce qui limite le relais : le carburant (litres) ou l'énergie virtuelle (% du réservoir d'énergie, LMU). */
export type FuelUnit = "litres" | "energy";

export interface Stint {
  from_lap: number;
  to_lap: number;
  /** Niveau avec lequel partir pour ce relais (l, ou % d'énergie). */
  amount: number;
  /** Énergie virtuelle : carburant que le ratio met avec ce niveau (l). */
  fuel_l: number | null;
  duration_s: number;
}

export type PlanKind = "attack" | "save";

export interface PlanOption {
  kind: PlanKind;
  stops: number;
  /** Consommation par tour à ne pas dépasser pour tenir ce plan. */
  target_per_lap: number;
  /** Économie demandée (part : 0,05 = 5 %), plan économie seulement. */
  saving: number | null;
  stints: Stint[];
  window: [number, number] | null;
}

export interface Strategy {
  laps: number;
  unit: FuelUnit;
  total: number;
  stops: number;
  stints: Stint[];
  window: [number, number] | null;
  save_per_lap: number | null;
  laps_per_tank: number | null;
  options: PlanOption[];
  fuel_ratio: number | null;
  fuel_limited: boolean;
  capacity: number | null;
  summary: string;
}

export type EngineerMode = "auto" | "attack" | "save";

export interface EngineerPlan {
  mode: EngineerMode;
  margin_laps: number;
}

export type Verdict = "lift" | "on_target" | "push";

/** Dernière consigne de l'ingénieur de course (en course). */
export interface EngineerCall {
  mode: EngineerMode;
  stops_left: number;
  stint: number;
  stints: number;
  target_per_lap: number;
  per_lap: number;
  verdict: Verdict;
  box_lap: number | null;
  laps_to_box: number | null;
  fill: number | null;
  fill_fuel_l: number | null;
  fuel_ratio: number | null;
  fuel_limits: boolean;
  finish_spare_laps: number | null;
  laps_left: number;
  /** MFD du jeu (LMU) : énergie réglée pour le prochain arrêt (%), tours que le jeu compte avec le niveau conseillé. */
  mfd_energy: number | null;
  game_laps_for_fill: number | null;
  laps_after_stop: number | null;
  /** Base du niveau à régler : tours après l'arrêt et consommation retenue (0.61). */
  fill_laps?: number | null;
  fill_per?: number | null;
  /** Avant l'entrée des stands (0.61.1, box appris ou non) : chiffre définitif à l'entrée. */
  fill_provisional?: boolean;
  /** À l'entrée des stands : niveau dit avant quand le chiffre ou le ratio a changé (« correction », 0.61.1). */
  fill_corrected_from?: number | null;
}

export interface RaceStrategyView {
  strategy: Strategy;
  unit: FuelUnit;
  measured_unit: FuelUnit;
  per_lap: number;
  per_lap_measured: number | null;
  per_lap_max: number | null;
  fuel_per_lap_l: number | null;
  lap_time_s: number;
  lap_time_measured: number | null;
  tank: number | null;
  tank_measured: number | null;
  laps_used: number;
  tyre_wear_per_lap: [number, number, number, number] | null;
  default_length: RaceLength;
  fuel_ratio_measured: number | null;
  fuel_ratio_suggested: number | null;
  fuel_ratio: number | null;
  fuel_tank_l: number | null;
  engineer: EngineerPlan;
  /** Catégorie la plus rapide : pas de tour en plus en fin de course au temps. */
  top_class: boolean;
  /** Temps perdu par arrêt mesuré (s) et nombre d'arrêts mesurés sur ce circuit. */
  pit_loss_s: number | null;
  pit_stops_measured: number;
  /** Consommation par tour annoncée par le jeu (même unité que per_lap). */
  game_per_lap: number | null;
  /** Durée de la course chargée dans le jeu (min). */
  game_minutes: number | null;
  /** Temps au tour pris dans l'estimation du jeu (aucun tour mesuré). */
  lap_time_from_game: boolean;
  /** Comparaison des stratégies possibles (temps au stand mesuré, incertitude). */
  options: RaceOptions | null;
}

export interface StrategyOverrides {
  unit?: FuelUnit | null;
  per_lap?: number | null;
  lap_time_s?: number | null;
  tank?: number | null;
  fuel_ratio?: number | null;
}

/** Relais en cours (coach en direct). */
export interface LiveFuel {
  unit: FuelUnit;
  level: number;
  capacity: number | null;
  fuel_l: number | null;
  per_lap: number | null;
  laps_in_tank: number | null;
  laps_left: number | null;
  need_to_finish: number | null;
  stops_needed: number | null;
  save_per_lap: number | null;
  fuel_ratio: number | null;
  fuel_laps: number | null;
  engineer: EngineerCall | null;
}

export interface TrackEdges {
  left: [number, number][];
  right: [number, number][];
  /** « laps » : estimés d'après tes tours ; « tum » : largeur mesurée. */
  source: string;
}

/** Relevé de la piste d'après tes tours : vibreurs, peinture, hors-piste, bords. */
export interface TrackOverlay {
  kerbs: [number, number][];
  lines: [number, number][];
  off: [number, number][];
  edges: TrackEdges | null;
  laps: number;
  sessions: number;
}

export interface CarProfile {
  car_id: number | null;
  class: string | null;
  fuel_max_l: number | null;
  max_fuel_pct: number | null;
  redline_rpm: number | null;
  shift_rpm: number | null;
  gears: number | null;
  electric: boolean | null;
  est_lap_s: number | null;
}

export interface TrackProfile {
  track_id: number | null;
  short_name: string | null;
  city: string | null;
  country: string | null;
  turns: number | null;
  kind: string | null;
}

export interface SessionProfile {
  car: CarProfile;
  track: TrackProfile;
}

export interface BankMatch {
  venue: string;
  layout: string;
  country: string;
  length_m: number;
  fit_m: number;
}

export interface UntypedReference {
  session_id: number;
  driver: string;
  lap_time_s: number | null;
}

export interface SessionDetail {
  untyped_references: UntypedReference[];
  profile: SessionProfile | null;
  bank: BankMatch | null;
  id: number;
  meta: SessionMeta;
  laps: LapRow[];
  best_lap_id: number | null;
  theoretical_best_s: number | null;
  consistency: Consistency | null;
  personal_reference_lap_id: number | null;
  /** Tour lancé complet le plus rapide, même invalide. */
  fastest_lap_id: number | null;
  /** Référence par défaut : perso, sinon meilleur tour propre, sinon le plus rapide. */
  analysis_reference_lap_id: number | null;
  off_tracks: OffTrackZone[];
  /** Libellé de la référence perso quand elle vient d'un autre pilote ou d'une autre session. */
  reference_label: string | null;
  risk: CornerRisk[];
  risk_headline: string | null;
  /** Coach de course (courses iRacing). */
  race: RaceReport | null;
  debrief: RaceDebrief | null;
  regularity: RegularityReport | null;
  attack: AttackItem[];
}

export type IncidentKind = "loss_of_control" | "off_track" | "world_contact" | "world_collision" | "car_contact" | "car_collision" | "other";

export interface IncidentView {
  lap: number;
  dist_m: number;
  corner: string | null;
  kind: IncidentKind;
  points: number;
  label: string;
  lap_loss_s: number | null;
}

export interface RaceInsight {
  kind: "danger" | "warning" | "good" | "info";
  title: string;
  detail: string;
}

export interface RaceReport {
  field_size: number;
  start_position: number | null;
  finish_position: number | null;
  positions_gained: number | null;
  positions: [number, number][];
  incidents: IncidentView[];
  incident_total: number;
  hotspots: { corner: string; count: number; points: number; laps: number[] }[];
  pace: { laps: number; best_s: number; median_s: number; spread_s: number; first_third_s: number; last_third_s: number } | null;
  my_irating: number | null;
  field_irating: number | null;
  irating_rank: number | null;
  my_qualify_s: number | null;
  pole_s: number | null;
  race_lap_as_qualify: number | null;
  headline: string;
  insights: RaceInsight[];
}

export type RiskVerdict = "secure" | "cuts" | "push" | "fine" | "insufficient";

export interface CornerRisk {
  name: string;
  apex_m: number;
  entry_m: number;
  exit_m: number;
  passes: number;
  offs: number;
  off_rate: number;
  mean_clean_s: number | null;
  best_clean_s: number | null;
  mean_off_s: number | null;
  off_cost_s: number | null;
  gain_available_s: number | null;
  expected_cost_s: number;
  verdict: RiskVerdict;
  sessions: number;
  message: string;
}

export interface OffTrackZone {
  at_m: number;
  corner: string | null;
  laps: number[];
}

export interface Resampled {
  step_m: number;
  dist: number[];
  time: number[];
  speed_kmh: number[];
  throttle: number[];
  brake: number[];
  gear: number[] | null;
  steer_deg: number[] | null;
  x: number[] | null;
  y: number[] | null;
  coverage: number;
  source_density: number;
}

export interface CornerDef {
  id: number;
  name: string;
  search_start_m: number;
  entry_m: number;
  apex_m: number;
  exit_m: number;
}

export interface CornerMetrics {
  corner_id: number;
  time_s: number;
  brake_on_m: number | null;
  brake_peak: number;
  min_speed_kmh: number;
  min_speed_at_m: number;
  throttle_on_m: number | null;
  exit_speed_kmh: number;
  throttle_ramp_s: number | null;
  steer_reversals: number | null;
}

export interface CornerComparison {
  corner: CornerDef;
  reference: CornerMetrics;
  compared: CornerMetrics;
  time_delta_s: number;
  /** Écart de trajectoire à l'apex (m) : positif = plus à l'intérieur que la référence. */
  apex_offset_m: number | null;
  /** Temps perdu par phase (bornes communes aux deux tours) ; la somme vaut `time_delta_s`. */
  phases: PhaseLoss[];
  /** Points de freinage mesurés au canal frein, vitesse mini et remise des gaz (analysis/braking.rs). */
  braking: BrakeCompare;
  /** Phrase d'ingénieur chiffrée tirée de `braking`. */
  braking_sentence: string;
}

export interface BrakeZone {
  start_m: number;
  end_m: number;
  peak: number;
}

export interface BrakeCompare {
  reference: BrakeZone | null;
  compared: BrakeZone | null;
  /** > 0 : tu freines plus tard que la référence (m). */
  brake_gap_m: number | null;
  /** > 0 : tu passes plus vite à la corde (km/h). */
  min_speed_gap_kmh: number;
  /** > 0 : tu remets les gaz plus tard (m). */
  throttle_gap_m: number | null;
  /** Pourquoi le freinage n'est pas comparé. */
  missing: string | null;
}

export type CornerPhase = "freinage" | "entree" | "milieu" | "sortie";

export interface PhaseLoss {
  phase: CornerPhase;
  range_m: [number, number];
  /** Positif = le tour analysé perd du temps dans cette phase. */
  delta_s: number;
}

export interface PhaseStat {
  phase: CornerPhase;
  /** Perte médiane par tour (s). */
  median_s: number;
  laps_losing: number;
  laps: number;
}

export interface Evidence {
  label: string;
  reference: string;
  compared: string;
  delta: string;
}

export interface Insight {
  id: string;
  title: string;
  priority: Priority;
  est_gain_s: [number, number] | null;
  segment: string | null;
  segment_range_m: [number, number] | null;
  explanation: string;
  evidence: Evidence[];
  confidence: Confidence;
  confidence_notes: string[];
  recommendation: string;
  goal: GoalSuggestion | null;
}

export type GoalMetric =
  | { kind: "brake_point"; apex_m: number; target_m: number }
  | { kind: "min_speed"; apex_m: number; target_kmh: number }
  | { kind: "exit_speed"; apex_m: number; target_kmh: number }
  | { kind: "throttle_on"; apex_m: number; target_m: number }
  | { kind: "consistency"; target_sd_s: number }
  | { kind: "clean_laps"; target: number }
  | { kind: "corner_clean"; apex_m: number; target_rate: number };

export interface GoalSuggestion {
  title: string;
  metric: GoalMetric;
}

export interface GoalResult {
  laps_evaluated: number;
  laps_ok: number;
  achieved: boolean;
  summary: string;
}

export interface GoalView {
  id: number;
  title: string;
  track_key: string;
  created_at_unix: number;
  result: GoalResult | null;
  evaluated_session_id: number | null;
}

export interface AutoLogStatus {
  enabled: boolean | null;
  path: string;
}

export interface ExportSummary {
  path: string;
  bytes: number;
  laps: number;
}

export interface LapSummary {
  lap_id: number;
  number: number;
  lap_time_s: number | null;
  clean: boolean;
  coverage: number;
  driver?: string | null;
}

export interface Comparison {
  step_m: number;
  length_m: number;
  reference: LapSummary;
  compared: LapSummary;
  ref_trace: Resampled;
  cmp_trace: Resampled;
  delta_s: number[];
  /** Écart latéral à distance égale (m), positif = à gauche de la référence. */
  line_offset_m: number[] | null;
  ref_off_track_m: [number, number][];
  cmp_off_track_m: [number, number][];
  corners: CornerComparison[];
  insights: Insight[];
  warnings: string[];
}

export type InsertOutcome = { status: "inserted" | "duplicate"; session_id: number };

export interface ImportReport {
  path: string;
  outcome: InsertOutcome | null;
  laps: number;
  error: string | null;
}

export type MonitorState =
  | { state: "no_simulator" }
  | { state: "game_detected"; sim: SimId }
  | { state: "waiting_for_session"; sim: SimId }
  | { state: "session_active"; sim: SimId }
  | { state: "session_ended"; sim: SimId }
  | { state: "importing"; detail: string };

export interface LiveSnapshot {
  connected: boolean;
  on_track: boolean;
  session_time_s: number;
  lap: number;
  lap_dist_pct: number;
  speed_kmh: number;
  gear: number;
  throttle: number;
  brake: number;
  tick: number;
  disk_logging: boolean | null;
}

export interface StatusPayload {
  state: MonitorState;
  label: string;
  running: SimId[];
  live: LiveSnapshot | null;
  importing: string | null;
  last_auto_import: string | null;
  /** Derniers messages radio du coach en direct (le plus récent en dernier). */
  coach: CoachMessage[];
  muted: boolean;
  coach_repeat: string | null;
  coach_point: string | null;
  coach_plan: string | null;
  coach_fuel: string | null;
  coach_strategy?: string | null;
  fuel_live?: LiveFuel | null;
}

export type PttBinding =
  | { type: "hid"; vid: number; pid: number; button: number; name: string }
  | { type: "joystick"; id: number; button: number; name: string }
  | { type: "key"; vk: number; name: string };

export interface PttEvent {
  state: "listening" | "done" | "error";
  heard: string | null;
  command: "repeat" | "mute" | "resume" | "status" | "plan" | "fuel" | "strategy" | null;
  error: string | null;
}

export interface CoachMessage {
  kind: "info" | "focus" | "invalid" | "callout" | "reply" | "beep" | "strategy";
  lap: number;
  text: string;
  focus: string | null;
  focus_loss_s: number | null;
  lap_delta_s: number | null;
  lap_time_s: number | null;
}

export interface CoachEvent {
  message: CoachMessage;
  speak: boolean;
  /** Texte prononcé s'il diffère du message (ingénieur et coach au même passage de ligne). */
  say?: string;
}

export interface Capabilities {
  live_telemetry: Support;
  post_session_import: Support;
  position_xy: Support;
  tyres: Support;
  damage: Support;
  weather: Support;
  replay: Support;
  data_source: string;
  notes: string[];
}

export interface ConnectorInfo {
  id: SimId;
  name: string;
  process_names: string[];
  capabilities: Capabilities;
  install: { installed: boolean | null; detail: string };
  import_extensions: string[];
  default_import_dir: string | null;
}

export interface ProgressZone {
  segment: string;
  range_m: [number, number];
  occurrences: number;
  laps_compared: number;
  avg_loss_s: number;
  max_loss_s: number;
  typical_issue: string;
  example: Insight;
  phases: PhaseStat[];
  /** Phase qui coûte le plus à chaque tour (médiane ≥ 0,03 s sur au moins la moitié des tours). */
  main_phase: PhaseStat | null;
}

export interface Dashboard {
  active_goal: GoalView | null;
  next_goal_suggestion: GoalSuggestion | null;
  last_session: SessionSummary | null;
  theoretical_best_s: number | null;
  progress_zones: ProgressZone[];
  consistency_trend: [number, number][];
  next_goal: string | null;
  total_sessions: number;
}

export interface AppSettings {
  iracing_telemetry_dir: string | null;
  units: "metric" | "imperial";
  live_enabled: boolean;
  sample_rate_hz: number;
  auto_import: boolean;
  coach_in_race: boolean;
  coach_audio: boolean;
  coach_min_interval_s: number;
  log_level: string;
  cloud_enabled: boolean;
  beginner_mode: boolean;
  check_updates: boolean;
  mobile_export_dir: string | null;
  garage61_token: string | null;
  garage61_auto: boolean;
  watch_downloads: boolean;
  garage61_drivers: string[];
  downloads_dir: string | null;
  /** « windows » ou identifiant d'une voix naturelle. */
  coach_voice: string;
  /** Volume de la voix du coach, 0 à 100. */
  coach_volume: number;
  /** Annonce courte juste avant le virage du focus. */
  coach_callouts: boolean;
  /** Bips de freinage sur le virage du focus. */
  coach_brake_beeps: boolean;
  azure_tts_key: string | null;
  azure_tts_region: string | null;
  /** Commandes vocales au volant. */
  voice_commands: boolean;
  ptt_binding: PttBinding | null;
  /** Clé API Claude du débrief IA (vide = désactivé). */
  ai_api_key: string | null;
  ai_model: string;
  /** anthropic, gemini, mistral, groq, ollama. */
  ai_provider: string;
  /** Repères de freinage vers les LEDs du volant (plugin SimHub). */
  led_cues: boolean;
  led_port: number;
  engineer_calls: boolean;
}

export interface ChatMessage {
  role: "user" | "assistant";
  text: string;
}

export interface ChatReply {
  text: string;
  input_tokens: number;
  cached_tokens: number;
  output_tokens: number;
  cost_usd: number;
}

export interface SessionFilter {
  sim?: SimId;
  track?: string;
  car?: string;
  kind?: SessionKind;
  from_unix?: number;
  to_unix?: number;
  /** true : uniquement les références externes. */
  external?: boolean;
}

export interface CircuitOverview {
  setup: SetupType | null;
  sim: SimId;
  track: string;
  track_config: string | null;
  car: string;
  track_length_m: number | null;
  sessions: number;
  laps: number;
  timed_laps: number;
  clean_laps: number;
  best_clean_s: number | null;
  best_any_s: number | null;
  first_unix: number;
  last_unix: number;
  corner_names: "exact" | "aligned" | "bank" | "none";
  external_reference: [string, number] | null;
}

export interface HistoryLap {
  lap_id: number;
  session_id: number;
  session_kind: SessionKind;
  started_at_unix: number;
  number: number;
  kind: LapKind;
  lap_time_s: number | null;
  clean: boolean;
  off_track: boolean;
  incident: boolean;
  is_reference: boolean;
  delta_to_best_s: number | null;
  personal_best_at_time: boolean;
}

/** Récupération de tes sessions depuis Garage 61. */
export interface RecoverReport {
  sessions: number;
  laps: number;
  messages: string[];
}

export interface VoiceInfo {
  id: string;
  label: string;
  installed: boolean;
}

export interface PlanItem {
  title: string;
  why: string;
  apex_m: number | null;
  spoken: string;
  result: GoalResult | null;
}

export interface PlanView {
  id: number;
  created_at_unix: number;
  track: string;
  car: string;
  objectives: PlanItem[];
  evaluated_session_id: number | null;
  spoken: string;
}

export interface PassDifference {
  metric: "brake" | "min_speed" | "throttle" | "exit_speed";
  fast: number;
  slow: number;
  label: string;
}

export interface CornerRegularity {
  name: string;
  apex_m: number;
  passes: number;
  best_s: number;
  median_s: number;
  gain_s: number;
  best_lap: number;
  brake_spread_m: number | null;
  differences: PassDifference[];
  advice: string;
  best_brake_m: number | null;
  usual_brake_m: number | null;
  best_min_kmh: number;
  usual_min_kmh: number;
  best_throttle_m: number | null;
  usual_throttle_m: number | null;
}

/** Plan d'attaque (analysis/attack.rs) : repère tiré de ton meilleur passage propre. */
export interface AttackItem {
  corner: string;
  apex_m: number;
  kind: "brake" | "min_speed" | "throttle";
  /** Distance depuis la ligne (m) pour freinage et gaz ; km/h pour la vitesse mini. */
  target: number;
  vs_usual: number;
  best_lap: number;
  gain_s: number;
  text: string;
}

export interface RegularityReport {
  laps: number;
  total_gain_s: number;
  corners: CornerRegularity[];
  headline: string;
}

// --- Setups LMU (setup.rs, lmu_probe.rs) ---------------------------------------------------------

export interface SetupEntry {
  path: string;
  name: string;
  track: string;
  vehicle_class: string;
  modified_unix: number;
}

export interface SetupLibraryView {
  found: string[];
  dir: string | null;
  files: SetupEntry[];
}

export interface SetupChange {
  group: string;
  label: string;
  key: string;
  from: string;
  to: string;
  from_index: number;
  to_index: number;
  steps: number;
  meaning: string | null;
}

export interface SetupComparison {
  a: string;
  b: string;
  same_car: boolean;
  vehicle_a: string;
  vehicle_b: string;
  changes: SetupChange[];
  unchanged: number;
}

export interface ProbeField {
  name: string;
  filled_pct: number;
  min: number;
  max: number;
  mean: number;
}

export interface ProbeApiRead {
  name: string;
  path: string;
  ok: boolean;
  bytes: number;
  error: string | null;
}

export interface ProbeReport {
  stem: string;
  car: string;
  track: string;
  game_version: number;
  frames: number;
  fields: ProbeField[];
  api: ProbeApiRead[];
  garage: { settings: number; with_range: number; presets: number | null; optimal_conditions: boolean | null };
}

/** Débrief de course (analysis/debrief.rs). */
export interface StopFact {
  lap: number;
  lane_s: number;
  still_s: number;
  energy_in: number;
  energy_out: number;
  fuel_in_l: number;
  fuel_out_l: number;
}

export interface TimeLoss {
  kind: "errors" | "stops" | "overfill" | "pace" | "class_pace";
  seconds: number;
  title: string;
  detail: string;
}

export interface DebriefAction {
  title: string;
  detail: string;
  seconds: number | null;
}

export interface StintPace {
  from_lap: number;
  to_lap: number;
  laps: number;
  median_s: number;
  first_half_s: number;
  second_half_s: number;
  /** Où le temps se perd d'une moitié du relais à l'autre (virage, phase), usure des pneus. */
  drift: StintDrift | null;
}

export interface PhaseDrift {
  corner: string;
  phase: CornerPhase;
  /** Seconde moitié moins première (s) ; positif = plus lent en fin de relais. */
  drift_s: number;
}

export interface StintDrift {
  laps_first: number;
  laps_second: number;
  by_phase: [CornerPhase, number][];
  top: PhaseDrift[];
  total_s: number;
  wear_front_pct: number | null;
  wear_rear_pct: number | null;
  summary: string | null;
}

export interface RaceDebrief {
  median_s: number;
  clean_laps: number;
  race_laps: number;
  losses: TimeLoss[];
  stints: StintPace[];
  stops: StopFact[];
  energy_per_lap: number | null;
  energy_finish: number | null;
  spare_laps: number | null;
  fill_needed: number | null;
  fill_set: number | null;
  actions: DebriefAction[];
  missing: string[];
  /** Rythme face à ta catégorie (courses enregistrées depuis Apex 0.39). */
  class_pace: ClassPaceView | null;
  /** Usure anormale d'un pneu sur un tour (≥ 3 × la médiane), avec l'endroit et ce qui a été mesuré. */
  wear_events: WearEvent[];
  /** Fin de course (0.60) : arrivée prouvée et tours annoncés aux 5 derniers passages, rejoués. */
  flag?: FlagReview | null;
}

export interface FlagFinish {
  et: number;
  total_laps: number;
  chrono_zero_et: number;
  leader_flag_et: number;
}

export interface FlagCall {
  /** Passages restants avant l'arrivée (5 … 1). */
  before_finish: number;
  total_laps: number;
  /** Chrono restant à ce passage (s, négatif après la fin du chrono). */
  chrono_left_s: number;
  /** Tours restants calculés par l'ingénieur rejoué (pas une phrase entendue). */
  computed: number | null;
  actual: number;
  /** computed − actual : négatif = sous-estimation. */
  error: number | null;
  /** Phrase que l'ingénieur rejoué produit à ce passage ; jamais présentée comme entendue. */
  replayed_line: string | null;
}

export interface FlagReview {
  finish: FlagFinish | null;
  excluded: string | null;
  calls: FlagCall[];
  exact: number;
  under: number;
  over: number;
  silent: number;
}

export interface ClassPaceView {
  laps: number;
  cars: number;
  /** Écart médian par tour avec la médiane de la catégorie (s ; positif = plus lent). */
  gap_s: number;
  faster_laps: number;
  class_median_s: number;
  class_best_s: number;
  first_half_gap_s: number;
  second_half_gap_s: number;
}

/** Retour testeur exporté (feedback.rs). */
export interface FeedbackSummary {
  path: string;
  files: string[];
  bytes: number;
}

/** Dernière séance vue dans le jeu (lmu_probe.rs). */
export interface GameFacts {
  track: string;
  car: string;
  car_class: string | null;
  session: number;
  at_unix: number;
  minutes: number | null;
  energy_per_lap_pct: number | null;
  fuel_per_lap_l: number | null;
  fuel_ratio: number | null;
  est_lap_s: number | null;
}

// --- Diagnostic setup (LMU, étape 2) : mesures seulement, aucun conseil -----------------------------

export interface DiagStat {
  value: number;
  unit: string;
  laps: number;
  /** Écart entre le 9e et le 1er décile des valeurs par tour. */
  spread: number;
}

export interface DiagFinding {
  text: string;
  value: number;
  unit: string;
  laps: number;
  spread: number;
}

export interface TyreDiag {
  wheel: string;
  outer: DiagStat | null;
  middle: DiagStat | null;
  inner: DiagStat | null;
  inner_minus_outer: DiagStat | null;
  middle_minus_edges: DiagStat | null;
  carcass: DiagStat | null;
  inner_layer: DiagStat | null;
  /** Échelle du HUD du jeu, ESTIMÉE : (carcasse + couche interne) / 2. Jamais comparée à l'idéal. */
  game_scale: DiagStat | null;
  pressure_hot: DiagStat | null;
  pressure_set: string | null;
}

export interface BrakeDiag {
  wheel: string;
  median: DiagStat | null;
  peak: DiagStat | null;
}

export interface LockZone {
  corner: string;
  wheel: string;
  events: number;
  laps: number;
  slip_pct: number;
}

export interface HeightDiag {
  wheel: string;
  median: DiagStat | null;
  low: DiagStat | null;
  spikes_under_5mm: number;
  low_zone: string | null;
}

export type BalancePhase = "entree" | "milieu" | "sortie";
export type BalanceTrend = "sous_vire" | "pas_d_ecart" | "survire";

export interface BalanceZone {
  corner: string;
  phase: BalancePhase;
  trend: BalanceTrend;
  ratio: DiagStat;
  countersteer_pct: number;
}

export interface SetupRow {
  key: string;
  label: string;
  group: string;
  step: number;
  min: number;
  max: number;
  display: string;
}

export interface SetupDiagnosis {
  car: string;
  track: string;
  laps_used: number;
  tyres: TyreDiag[];
  tyre_findings: DiagFinding[];
  brakes: BrakeDiag[];
  locks: LockZone[];
  heights: HeightDiag[];
  height_findings: DiagFinding[];
  balance: BalanceZone[];
  setup: SetupRow[];
  missing: string[];
  temperature_note: string;
  game_scale_note: string;
}

export interface WearEvent {
  lap: number;
  wheel: string;
  wear_pct: number;
  median_pct: number;
  at: string | null;
  detail: string;
}

// --- Essai setup guidé (étape 3) : un essai, puis un verdict mesuré ---------------------------------

export interface Trial {
  axle: string;
  label: string;
  keys: string[];
  current: SetupRow[];
  direction: string;
  steps: number;
  metric: "inner_minus_outer" | "middle_minus_edges";
  measured: number;
  spread: number;
  laps: number;
  why: string;
  what: string;
  protocol: string;
  at_limit: boolean;
}

export interface TrialVerdict {
  applied: boolean;
  applied_text: string;
  others_changed: string[];
  before: number | null;
  after: number | null;
  effect: number | null;
  threshold: number | null;
  significant: boolean;
  lap_before_s: number | null;
  lap_after_s: number | null;
  text: string;
}

export interface SetupTrialReport {
  proposal: Trial | null;
  no_proposal: string | null;
  verdict: TrialVerdict | null;
}

/** Conditions de piste d'une référence (miroir de `analysis::references::Conditions`). */
export type RefConditions = "sec" | "humide" | "inconnu";

/** Une élection de la bibliothèque de références (miroir de `storage::AutoReference`). */
export interface AutoReference {
  id: number;
  sim: SimId;
  track: string;
  track_config: string | null;
  car: string;
  setup: SetupType | null;
  conditions: RefConditions;
  car_class: string | null;
  session_id: number;
  lap_number: number;
  lap_time_s: number;
  session_started_at: number;
  elected_at: number;
  active: boolean;
  retired_reason: string | null;
}

/** Combinaison de la bibliothèque : référence active et versions précédentes (miroir de `service::ReferenceEntry`). */
export interface ReferenceEntry extends AutoReference {
  lap_id: number | null;
  history: AutoReference[];
}

/** Temps d'un arrêt, mesuré sur les arrêts enregistrés (miroir de `race_options::PitModel`). */
export interface PitModel {
  lane_s: number;
  lane_sd_s: number;
  refill_s_per_unit: number;
  stops: number;
}

/** Une stratégie candidate (miroir de `race_options::Candidate`). */
export interface RaceCandidate {
  stops: number;
  saving: number;
  target_per_lap: number;
  laps: number;
  window: [number, number] | null;
  fills: number[];
  pit_time_s: number | null;
  pit_time_sd_s: number | null;
  arrival_laps: number;
  arrival_sd_laps: number;
  breakeven_s_per_lap: number | null;
  wear_left_pct: number | null;
}

export type RaceVerdict =
  | { kind: "clear"; best: number; second: number; delta_s: number; sd_s: number }
  | { kind: "equivalent"; safest: number; others: number[]; delta_s: number; sd_s: number }
  | { kind: "only"; best: number }
  | { kind: "unknown"; reason: string };

/** Comparaison des stratégies (miroir de `race_options::Options`). */
export interface RaceOptions {
  unit: FuelUnit;
  candidates: RaceCandidate[];
  verdict: RaceVerdict;
  missing: string[];
  radio: string;
  pit_model: PitModel | null;
}

/** Mémoire d'essais setup (miroir de `analysis::setup_memory`). */
export interface MemoryChange {
  key: string;
  label: string;
  from: string;
  to: string;
  steps: number;
}
export interface MeasuredEffect {
  what: string;
  before: number;
  after: number;
  effect: number;
  threshold: number;
  significant: boolean;
}
export type EntryStatus = "validated" | "not_conclusive" | "not_attributable" | "no_change";
export interface MemoryEntry {
  from_session: number;
  to_session: number;
  from_started_at: number;
  to_started_at: number;
  changes: MemoryChange[];
  effects: MeasuredEffect[];
  status: EntryStatus;
  lap_before_s: number | null;
  lap_after_s: number | null;
  text: string;
}
export interface QueueItem {
  trial: Trial;
  sharpness: number;
  repeats: number;
  sessions_measured: number;
  tried: string | null;
}
export interface RecommendedSetup {
  base_session: number;
  changes: [MemoryChange, string][];
  text: string;
}
export interface SetupMemory {
  entries: MemoryEntry[];
  queue: QueueItem[];
  skipped: string[];
  recommended: RecommendedSetup | null;
  consumption: [number, string, number, number, string][];
  missing: string[];
}
