import type { Profile, StepChange } from "../api/use-profile";

export type StepKey = StepChange["step"];
export type Step = { key: StepKey; slug: string; title: string };
export type PublishingGap = { item: string; label: string; step: Step; field: string; note?: string };

const identification: Step = { key: "identification", slug: "identificacao", title: "Identificação" };
const creci: Step = { key: "creci", slug: "creci", title: "CRECI" };
const contact: Step = { key: "contact", slug: "contato", title: "Contato e endereço" };
const serviceArea: Step = { key: "service_area", slug: "atuacao", title: "Atuação" };
const presentation: Step = { key: "presentation", slug: "apresentacao", title: "Apresentação" };
const bankDetails: Step = { key: "bank_details", slug: "dados-bancarios", title: "Dados bancários" };

export const steps = [identification, creci, contact, serviceArea, presentation, bankDetails];

export const profilePath = "/configuracoes/perfil";
export const internNote = "O CRECI de estagiário não permite anunciar em nome próprio.";
export const inactiveNote = "Só um CRECI ativo permite publicar imóveis.";
export const neededToPublish = "Necessário para publicar.";

export const isInactive = (status?: string | null) => status === "suspended" || status === "cancelled";

export function savedStep(profile: Profile, key: StepKey) {
  return profile.steps.find(({ step }) => step === key);
}

export function firstIncomplete(profile: Profile) {
  return steps.find(({ key }) => savedStep(profile, key)?.status !== "complete") ?? identification;
}

function creciGap({ public: { creci: saved } }: Profile): Pick<PublishingGap, "field" | "note"> {
  const intern = saved.type === "intern";
  const note = intern ? internNote : isInactive(saved.status) ? inactiveNote : undefined;
  if (!saved.number) return { field: "number", note };
  if (!saved.state) return { field: "state", note };
  return { field: !saved.type || intern ? "type" : "status", note };
}

const addressFields = ["zip_code", "street", "number", "district", "city", "state"] as const;

export function publishingGaps(profile: Profile): PublishingGap[] {
  return profile.missing_publishing_items.flatMap((item): PublishingGap[] => {
    switch (item) {
      case "document":
        return [{ item, label: "Documento", step: identification, field: "document" }];
      case "creci":
        return [{ item, label: "CRECI", step: creci, ...creciGap(profile) }];
      case "photo":
        return [{ item, label: "Foto", step: identification, field: "photo" }];
      case "address": {
        const field = addressFields.find((name) => !profile.private[name]) ?? "zip_code";
        return [{ item, label: "Endereço", step: contact, field }];
      }
      case "service_area":
        return [{ item, label: "Área de atuação", step: serviceArea, field: "cities" }];
      default:
        return [];
    }
  });
}

export function focusField(form: HTMLFormElement | null | undefined, name: string) {
  const control = form?.elements.namedItem(name);
  if (!(control instanceof HTMLElement)) return false;
  control.focus();
  return true;
}
