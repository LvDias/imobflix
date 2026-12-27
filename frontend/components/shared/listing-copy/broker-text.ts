import type { components } from "@/lib/api/schema";

export type Broker = components["schemas"]["CatalogueBrokerDto"];

// Always the two together, and the number is never cut from its state.
export const brokerText = ({ creci: { is_company, number, state }, professional_name }: Broker) =>
  `${professional_name} · CRECI-${state}\u00a0${number}${is_company ? "-J" : ""}`;
