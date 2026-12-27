import { placeLength } from "../schemas/follow-up";

const prefix = "Visita: ";

export const visitAction = (place: string) => `${prefix}${place}`;

export const placeOf = (action: string) => (action.startsWith(prefix) ? action.slice(prefix.length) : action);

export const cutPlace = (title: string) => [...title].slice(0, placeLength).join("");
