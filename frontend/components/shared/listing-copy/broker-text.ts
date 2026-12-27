import type { components } from "@/lib/api/schema";

export type Broker = components["schemas"]["CatalogueBrokerDto"];

// A company is known, and found, only with its J, which the profile may already have in the number.
export const creciNumber = ({ is_company, number }: Broker["creci"]) => (is_company && !/j$/i.test(number) ? `${number}-J` : number);

// The number is never cut from its state.
export const creciText = (creci: Broker["creci"]) => `CRECI-${creci.state}\u00a0${creciNumber(creci)}`;
export const brokerText = ({ creci, professional_name }: Broker) => `${professional_name} · ${creciText(creci)}`;
