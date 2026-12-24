export const sourceLabels = {
  organic: "Orgânico",
  ad: "Anúncio",
  repurchase: "Recompra",
  action: "Ação",
  agency_list: "Lista da imobiliária",
  capture: "Captação",
  site: "Site",
  other: "Outro",
};

export type LeadSource = keyof typeof sourceLabels;
