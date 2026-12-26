import type { BrowserContext } from "@playwright/test";
import { call, expect, heading, signUpOwner, test } from "./test";

const refresh = (context: BrowserContext) => call(context, "POST", "/sessions/refresh").then(({ status }) => status);
const me = (context: BrowserContext) => call(context, "GET", "/me").then(({ status }) => status);
const token = async (context: BrowserContext) => (await context.cookies()).find(({ name }) => name.endsWith("refresh"))?.value;

// Criterion 23 of docs/product/phase-1.md, with the tokens of the real server: it takes a replaced one for ten seconds.
test("a refresh token replaced a moment ago keeps the person in, and one replaced long ago ends that session only", async ({
  page,
  context,
  newContext,
}) => {
  const ana = await signUpOwner(context, "Ana");
  const otherDevice = await newContext();
  expect((await call(otherDevice, "POST", "/sign-in", { email: ana.email, password: ana.password })).status).toBe(200);
  // A tab that still holds the cookies from before the refresh of the other one.
  const lateTab = await newContext();
  await lateTab.addCookies(await context.cookies());
  const before = await token(context);
  expect(before).toBeTruthy();

  expect(await refresh(context)).toBe(204);
  const replacedAt = Date.now();
  const after = await token(context);
  expect(after).not.toBe(before);

  expect(await refresh(lateTab)).toBe(204);
  expect(Date.now() - replacedAt, "the late tab took too long to prove anything").toBeLessThan(10_000);
  expect(await token(lateTab), "the late tab gets access, and no refresh token of its own").toBe(before);
  expect([await me(lateTab), await me(context)]).toEqual([200, 200]);
  await page.goto("/clientes");
  await expect(heading(page, "Clientes")).toBeVisible();

  await page.waitForTimeout(replacedAt + 11_000 - Date.now());
  expect(await refresh(lateTab)).toBe(401);
  expect([await me(lateTab), await me(context), await refresh(context)]).toEqual([401, 401, 401]);
  expect(await me(otherDevice)).toBe(200);
  await page.reload();
  await expect(page).toHaveURL(/\/entrar\?/);
});
