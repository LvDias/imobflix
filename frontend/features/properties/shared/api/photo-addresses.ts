import type { components } from "@/lib/api/schema";

type Photo = components["schemas"]["PropertyPhotoDto"];
type Addresses = Record<string, { versions: Photo["versions"]; signedAt: number }>;
/** What a reading said, with the addresses of its photos by the id of each one. */
export type WithAddresses<Data> = Data & { addresses: Addresses };

// The addresses last 10 minutes.
export const addressLasts = 8 * 60_000;
export const shortestWait = 30_000;

// A photo made again, as with another logo of the account, has other files under the same id, and the old ones are erased some time after.
const filesOf = (versions: Photo["versions"]) => versions.map(({ url }) => url.split("?")[0]).join();

// A new signature would download again a photo that is already on the screen.
export function keepAddresses(photos: Photo[], last: Addresses = {}): Addresses {
  return Object.fromEntries(
    photos.map(({ id, versions }) => {
      const known = last[id];
      const isValid = known && filesOf(known.versions) === filesOf(versions) && Date.now() - known.signedAt < addressLasts;
      return [id, isValid ? known : { versions, signedAt: Date.now() }];
    }),
  );
}

/** Whether one of them may not open any more. */
export const hasExpired = (addresses: Addresses) =>
  Object.values(addresses).some(({ signedAt }) => Date.now() - signedAt >= addressLasts);

/** How long until the oldest address needs a new reading. */
export function addressesWait(addresses: Addresses = {}) {
  const oldest = Math.min(Date.now(), ...Object.values(addresses).map(({ signedAt }) => signedAt));
  return Math.max(oldest + addressLasts - Date.now(), shortestWait);
}

/** The same for a list whose rows have a cover. */
export function keepCovers<Row extends { cover?: Photo | null }, List extends { data: Row[] }>(
  next: List & { data: Row[] },
  last: WithAddresses<List> | undefined,
): WithAddresses<List> {
  const addresses = keepAddresses(next.data.flatMap(({ cover }) => cover ?? []), last?.addresses);
  const data = next.data.map((row) =>
    row.cover ? { ...row, cover: { ...row.cover, versions: addresses[row.cover.id].versions } } : row,
  );
  return { ...next, data, addresses };
}

export const coversWait = (list: WithAddresses<unknown> | undefined) =>
  list && Object.keys(list.addresses).length > 0 ? addressesWait(list.addresses) : false;
