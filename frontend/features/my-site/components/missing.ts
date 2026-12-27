import type { MySite, SiteForm } from "../api/use-my-site";
import { unfinished } from "../schemas/site";
import type { Broker } from "./broker";

export type Place = "address" | "look" | "contact";
export type Missing = { label: string; reason: string } & ({ place: Place } | { step: string });

const ofProfile: Record<MySite["missing"][number], Missing> = {
  professional_name: { label: "Nome profissional", reason: "Falta o nome profissional no seu perfil.", step: "identificacao" },
  document: { label: "CPF ou CNPJ", reason: "Falta o documento no seu perfil.", step: "identificacao" },
  creci: { label: "CRECI", reason: "Falta o CRECI no seu perfil.", step: "creci" },
  photo: { label: "Foto do perfil", reason: "Falta a foto no seu perfil.", step: "identificacao" },
  address: { label: "Endereço do perfil", reason: "Falta o seu endereço no perfil.", step: "contato" },
  service_area: { label: "Área de atuação", reason: "Falta a área de atuação no seu perfil.", step: "atuacao" },
  creci_check: { label: "Conferência do CRECI", reason: "O seu CRECI precisa de uma conferência aprovada pela nossa equipe.", step: "creci" },
};

// The server only says that it does not hold: the profile says why.
function missingCreci({ number, status, type }: Broker["creci"]): Missing {
  const step = "creci";
  if (status === "suspended") return { label: "CRECI suspenso", reason: "O CRECI do seu perfil está suspenso.", step };
  if (status === "cancelled") return { label: "CRECI cancelado", reason: "O CRECI do seu perfil está cancelado.", step };
  if (type === "intern") return { label: "CRECI de estagiário", reason: "O CRECI de estagiário não permite anunciar em nome próprio.", step };
  return number ? { label: "Dados do CRECI", reason: "Falta completar o CRECI no seu perfil.", step } : ofProfile.creci;
}

const checkReasons: Partial<Record<string, string>> = {
  not_asked: "Falta pedir a conferência do seu CRECI.",
  waiting: "O pedido de conferência do seu CRECI está na fila da nossa equipe.",
  request_changed: "O pedido de conferência do seu CRECI saiu da fila, porque você mudou os dados ou a foto.",
  data_changed: "Você mudou os dados que a nossa equipe conferiu. A conferência do CRECI não vale mais.",
  refused: "Não conseguimos conferir o seu CRECI. O motivo está no seu perfil.",
  suspended: "A conferência do seu CRECI foi suspensa. O motivo está no seu perfil.",
};

// Without the block of the check in the profile, only our team can solve it.
function missingCheck(state: Broker["check_state"]): Missing {
  const base = ofProfile.creci_check;
  if (!state) return { ...base, reason: `${base.reason} Fale com o suporte.` };
  return { ...base, reason: checkReasons[state] ?? base.reason };
}

// What the server asks for before it turns the site on, with the way to each.
export function missingToTurnOn(site: MySite, siteForm: SiteForm, broker: Broker): Missing[] {
  const missing: Missing[] = [];
  if (!site.address) missing.push({ label: "Endereço", reason: "Falta o endereço do site.", place: "address" });
  const headline = unfinished(site.headline);
  if (headline) {
    missing.push({ label: `Frase de abertura, que ainda tem ${headline}`, reason: "Falta terminar a frase de abertura.", place: "look" });
  }
  const consent = unfinished(siteForm.consent_text);
  if (siteForm.version === 0 || (!site.whatsapp && !site.has_active_form)) {
    missing.push({ label: "Contato", reason: "Falta um jeito de falar com você.", place: "contact" });
  } else if (consent) {
    missing.push({ label: `Texto da autorização, que ainda tem ${consent}`, reason: "Falta terminar o texto da autorização.", place: "contact" });
  }
  for (const item of site.missing) {
    if (item === "creci") missing.push(missingCreci(broker.creci));
    else if (item === "creci_check") missing.push(missingCheck(broker.check_state));
    else missing.push(ofProfile[item]);
  }
  const name = unfinished(broker.professional_name);
  if (name) missing.push({ label: `Nome profissional, que ainda tem ${name}`, reason: "Falta terminar o nome profissional.", step: "identificacao" });
  const presentation = unfinished(broker.presentation);
  if (presentation) {
    missing.push({ label: `Apresentação, que ainda tem ${presentation}`, reason: "Falta terminar a apresentação.", step: "apresentacao" });
  }
  return missing;
}
