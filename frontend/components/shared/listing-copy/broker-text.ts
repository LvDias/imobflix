import type { components } from "@/lib/api/schema";

export type Broker = components["schemas"]["CatalogueBrokerDto"];

// A company is known, and found, only with its J, which the profile may already have in the number.
export const creciNumber = ({ is_company, number }: Broker["creci"]) => (is_company && !/j$/i.test(number) ? `${number}-J` : number);

// Always the two together, and the number is never cut from its state.
export const brokerText = ({ creci, professional_name }: Broker) =>
  `${professional_name} · CRECI-${creci.state}\u00a0${creciNumber(creci)}`;
