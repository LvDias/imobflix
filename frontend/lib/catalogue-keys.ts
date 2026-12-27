import type { QueryClient } from "@tanstack/react-query";

// Everything read of the catalogue between brokers starts with this key, and leaves the memory with the access.
export const catalogueKey = ["catalogue"];
export const participationKey = [...catalogueKey, "participation"];
export const placesKey = [...catalogueKey, "places"];
export const offersKey = [...catalogueKey, "offers"];
const offerPagesKey = [...catalogueKey, "offer"];
export const offerKey = (id: string) => [...offerPagesKey, id];
export const requestsKey = [...catalogueKey, "requests"];
export const noticesKey = [...catalogueKey, "notices"];
export const ownAddressKey = (propertyId: string) => [...catalogueKey, "own-address", propertyId];
export const deskKey = [...catalogueKey, "desk"];
export const deskDraftKey = (propertyId: string) => [...deskKey, "draft", propertyId];

// What each change may have made old. Never the whole catalogue nor `offersKey`: each page of that list counts in the limit
// of the day. Asking, withdrawing, releasing, refusing and ending.
const changedByRequest = [requestsKey, noticesKey, offerPagesKey];
// Offering, choosing who sees, confirming and taking out, which also end requests.
export const changedByOffer = [deskKey, ...changedByRequest];

export const rereadRequests = (client: QueryClient) =>
  Promise.all(changedByRequest.map((queryKey) => client.invalidateQueries({ queryKey })));
