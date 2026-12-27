import type { APIRequestContext } from "@playwright/test";

// What differs in every request is left out: the address itself, the time, the nonce and the order of the scripts.
export async function answerTo(
  request: APIRequestContext,
  path: string,
  { asked = path.split("/").at(-1)!, cookie, ...more }: { asked?: string; cookie?: string; RSC?: string } = {},
) {
  const response = await request.get(path, { headers: { ...more, ...(cookie && { Cookie: cookie }) } });
  const headers = Object.entries(response.headers()).filter(([name]) => name !== "date");
  // An answer may have no policy. Its headers say so, and two answers where only one has it are not the same.
  const nonce = /'nonce-([^']+)'/.exec(response.headers()["content-security-policy"] ?? "")?.[1];
  const same = (text: string) => (nonce ? text.replaceAll(nonce, "NONCE") : text).replaceAll(asked, "ASKED");
  return { status: response.status(), headers: same(JSON.stringify(headers)), text: same(await response.text()).replace(/<script[\s\S]*?<\/script>/g, "") };
}
