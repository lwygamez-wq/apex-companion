// Fin de course (analysis/flag.rs) : textes du débrief. Tout chiffre vient du rejeu ; rien n'est jugé
// sans arrivée prouvée.
import type { FlagCall, FlagReview } from "./types";

const laps = (n: number) => `${n} tour${n > 1 ? "s" : ""}`;

/** Chrono restant au passage : « +5:43 », « −0:55 ». */
export function chronoText(s: number): string {
  const a = Math.round(Math.abs(s));
  return `${s < 0 ? "−" : "+"}${Math.floor(a / 60)}:${String(a % 60).padStart(2, "0")}`;
}

/** Verdict d'un passage : « exact », « 1 tour de trop », « 1 tour de moins (sous-estimé) », « pas de chiffre ». */
export function callVerdict(c: FlagCall): string {
  if (c.error == null) return "pas de chiffre";
  if (c.error === 0) return "exact";
  return c.error > 0 ? `${laps(c.error)} de trop` : `${laps(-c.error)} de moins (sous-estimé)`;
}

/** Phrase principale : dernière annonce vérifiable et résultat, ou pourquoi rien n'est jugé. */
export function flagHeadline(f: FlagReview): string {
  if (f.excluded) return `Fin de course non jugée : ${f.excluded}.`;
  const last = [...f.calls].reverse().find((c) => c.announced != null);
  if (!last) return "Arrivée prouvée, mais l'ingénieur ne donnait aucun chiffre aux derniers passages.";
  return `Dernière annonce vérifiable : au passage du tour ${last.total_laps} (chrono ${chronoText(last.chrono_left_s)}), ${laps(last.announced!)} annoncé${last.announced! > 1 ? "s" : ""} ; tu en as couru ${last.actual} : ${callVerdict(last)}.`;
}
