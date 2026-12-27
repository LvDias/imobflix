export const accessCookie = "__Host-access";

/** Set by the proxy only. `next.config.ts` sends a request that has it to an address that does not exist. */
export const outsiderHeader = "x-outsider";

export function isTeamAddress(pathname: string) {
  try {
    // Next also opens a page by its address with letters written as `%65`. Only the first part: what does not decode after it
    // is of the area too.
    return /^equipe(\/|$)/.test(decodeURIComponent(pathname.split("/")[1] ?? ""));
  } catch {
    return false;
  }
}

export async function isOfTheTeam(access: string | undefined, forwarded: string | null) {
  const api = process.env.API_INTERNAL_URL;
  if (!api || !access) return false;
  try {
    const { status } = await fetch(`${api}/api/platform/entry`, {
      headers: { Cookie: `${accessCookie}=${access}`, ...(forwarded && { "X-Forwarded-For": forwarded }) },
      cache: "no-store",
      signal: AbortSignal.timeout(2_000),
    });
    // 403: of the team, with new terms to accept. To anybody else the API only answers 404.
    return status === 200 || status === 403;
  } catch {
    return false;
  }
}
