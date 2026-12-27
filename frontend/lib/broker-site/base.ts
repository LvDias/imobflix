const root = "/corretor";

export const missingPage = "/_site-not-found";

export interface SiteAddress {
  address: string;
  path: string;
}

export function findSite({ pathname }: { pathname: string }): SiteAddress | undefined {
  const [, first, address, ...rest] = pathname.split("/");
  if (`/${first}` !== root || !address) return undefined;
  return { address, path: rest.map((part) => `/${part}`).join("") };
}

export const siteBase = (address: string) => `${root}/${address}`;
