import type { BrowserContext } from "@playwright/test";
import { agencyApiUrl, webUrl } from "./stack";
import { expect, get, shownAccount, type Schemas } from "./test";

export type Chat = Schemas["AssistantDto"];
type Answer<Data> = { status: number; body?: { data?: Data; error?: { code: string } } };

export const withoutTheKey = `${webUrl}/api`;
export const withTheKey = agencyApiUrl;

export async function ask<Data = Chat>(
  api: string,
  context: BrowserContext,
  method: string,
  path: string,
  data?: unknown,
): Promise<Answer<Data>> {
  const headers = { Origin: webUrl, ...(method !== "GET" && (await shownAccount(context))) };
  const response = await context.request.fetch(`${api}${path}`, { method, data, headers });
  const text = await response.text();
  return { status: response.status(), body: text ? JSON.parse(text) : undefined };
}

export async function readChat(context: BrowserContext, api = withTheKey) {
  const { status, body } = await ask(api, context, "GET", "/assistant");
  expect(status, JSON.stringify(body)).toBe(200);
  return body!.data!;
}

export const choose = (context: BrowserContext, enabled: boolean, text_version: number, api = withTheKey) =>
  ask(api, context, "PUT", "/assistant", { enabled, text_version });

export async function turn(owner: BrowserContext, enabled: boolean, text_version: number) {
  const { status, body } = await choose(owner, enabled, text_version);
  expect(status, JSON.stringify(body)).toBe(200);
  expect(body!.data!.status).toBe(enabled ? "on" : "off");
}

export const accountOf = async (context: BrowserContext) => (await get<Schemas["CurrentUserDto"]>(context, "/me")).workspace!.id;
