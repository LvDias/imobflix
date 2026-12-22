export const sourceLabels = {
  organic: "Orgânico",
  ad: "Anúncio",
  repurchase: "Recompra",
  action: "Ação",
  agency_list: "Lista da imobiliária",
  site: "Site",
  other: "Outro",
};

export type LeadSource = keyof typeof sourceLabels;
