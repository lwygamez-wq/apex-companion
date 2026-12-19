import { describe, expect, it } from "vitest";
import { callVerdict, chronoText, flagHeadline } from "./flag";
import type { FlagCall, FlagReview } from "./types";

const call = (b: number, a: number | null, x: number, chrono: number): FlagCall => ({ before_finish: b, total_laps: 37 - b, chrono_left_s: chrono, computed: a, actual: x, error: a == null ? null : a - x, replayed_line: null });
const review = (calls: FlagCall[]): FlagReview => ({ finish: { et: 3879, total_laps: 37, chrono_zero_et: 3727, leader_flag_et: 3878 }, excluded: null, calls, exact: 0, under: 0, over: 0, silent: 0 });

describe("fin de course", () => {
  it("dit le dernier calcul vérifiable et son résultat, jamais une annonce radio", () => {
    expect(flagHeadline(review([call(2, 2, 2, 43), call(1, 1, 1, -55)]))).toBe("Dernier calcul vérifiable : au passage du tour 36 (chrono −0:55), l'ingénieur comptait 1 tour ; tu en as couru 1 : exact.");
    // Dernier passage sans calcul : on remonte au précédent, le silence n'est pas un échec.
    expect(flagHeadline(review([call(2, 1, 2, 43), call(1, null, 1, -55)]))).toBe("Dernier calcul vérifiable : au passage du tour 35 (chrono +0:43), l'ingénieur comptait 1 tour ; tu en as couru 2 : 1 tour de moins (sous-estimé).");
    // Calcul présent sans phrase rejouée : jugé normalement.
    expect(review([call(1, 1, 1, -55)]).calls[0]?.replayed_line).toBeNull();
    expect(flagHeadline(review([call(2, null, 2, 43), call(1, null, 1, -55)]))).toBe("Arrivée prouvée, mais l'ingénieur rejoué ne calculait aucun chiffre aux derniers passages.");
    for (const h of [flagHeadline(review([call(1, 1, 1, -55)])), flagHeadline(review([call(1, null, 1, -55)]))]) expect(h).not.toMatch(/annonc|radio|dit /i);
  });
  it("ne juge rien sans arrivée prouvée", () => {
    expect(flagHeadline({ ...review([]), finish: null, excluded: "fin de chrono non enregistrée" })).toBe("Fin de course non jugée : fin de chrono non enregistrée.");
  });
  it("verdicts et chrono", () => {
    expect(callVerdict(call(3, 4, 3, 100))).toBe("1 tour de trop");
    expect(callVerdict(call(3, null, 3, 100))).toBe("pas de chiffre");
    expect(chronoText(343)).toBe("+5:43");
  });
});
