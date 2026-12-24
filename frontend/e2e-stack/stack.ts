import { execFileSync } from "node:child_process";
import { createHmac, randomInt } from "node:crypto";
import { expect } from "@playwright/test";

const port = Number(process.env.WEB_PORT ?? 3400);
export const webUrl = `http://localhost:${port}`;
export const bucketUrl = `http://localhost:${process.env.RUSTFS_PORT ?? port + 3}`;
export const agencyApiUrl = `http://localhost:${process.env.AGENCY_API_PORT ?? port + 6}/api`;
const project = process.env.E2E_PROJECT ?? "imobflix-e2e";
const mailUrl = `http://localhost:${process.env.MAILPIT_UI_PORT ?? port + 5}/api/v1`;

const docker = (...args: string[]) =>
  execFileSync("docker", args, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "pipe"] });

/** Every test signs people up from the same IP, so the daily limits start over before each one. */
export const resetLimits = () =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-qc", "TRUNCATE auth.rate_limits");

/** Tests that run side by side share the IP too, and together they pass its limit of sign-ups. */
export const resetSignUpsOfTheIp = () =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-qc",
    // The whole table at once: row by row it could cross with a request that holds the row of the IP.
    "BEGIN; LOCK TABLE auth.rate_limits IN EXCLUSIVE MODE; DELETE FROM auth.rate_limits WHERE scope IN ('sign_ups_per_ip', 'codes_per_ip'); COMMIT");

type TermMove = [requestId: string, term: "contest_until" | "attach_until", to: "today" | "yesterday"];

/**
 * Moves every date of one request to erase back, as if its clock alone had gone on: the day named is then today or
 * yesterday. Nobody else in the stack notices, and no test repeats how many days a term has.
 */
export const moveTerm = (...move: TermMove) => moveTerms(move);

/** All in one transaction: the routine another test started sees every request moved, or none. */
export function moveTerms(...moves: TermMove[]) {
  const moved = docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-tAc", moves.map(moving).join("; "));
  for (const [requestId, term] of moves) expect(moved, `${term} of ${requestId}`).toContain(requestId);
}

function moving([requestId, term, to]: TermMove) {
  const dates = ["contest_until", "attach_until"].map((name) => `${name} = ${name} - gap.days`);
  const instants = ["created_at", "contested_at", "attached_at"].map((name) => `${name} = ${name} - make_interval(days => gap.days)`);
  const today = "(now() AT TIME ZONE 'America/Sao_Paulo')::date";
  return `UPDATE customers.erasure_requests r SET ${[...dates, ...instants].join(", ")}
    FROM (SELECT id, ${term} - ${today} + ${to === "yesterday" ? 1 : 0} AS days FROM customers.erasure_requests) gap
    WHERE r.id = gap.id AND gap.id = '${requestId}' AND gap.days IS NOT NULL RETURNING r.id`;
}

/** Only this date, so that the request has something to be told and the latest `contest_until` of all. */
export const endAttachTermToday = (requestId: string) =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-qc",
    `UPDATE customers.erasure_requests SET attach_until = (now() AT TIME ZONE 'America/Sao_Paulo')::date WHERE id = '${requestId}'`);

/**
 * The routines of the API run when it starts, and then every hour. This one serves nobody, so it may start again.
 * Not `restart`, which fails when another test has just stopped it: here both succeed, whoever starts it.
 */
export function startRoutines() {
  stopRoutines();
  docker("start", `${project}-api-routines-1`);
}

export const stopRoutines = () => docker("stop", "-t", "5", `${project}-api-routines-1`);

export const databaseDump = () =>
  docker("exec", `${project}-postgres-1`, "pg_dump", "-U", "imobflix", "--data-only", "--inserts", "imobflix");

export const serviceLogs = (service: string) => {
  const name = `${project}-${service}-1`;
  return execFileSync("sh", ["-c", `docker logs ${name} 2>&1`], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
};

type Found = { messages: { ID: string }[] };

async function findMail(to: string, subject: string): Promise<Found> {
  const query = new URLSearchParams({ query: `to:"${to}" subject:"${subject}"` });
  const response = await fetch(`${mailUrl}/search?${query}`);
  if (!response.ok) throw new Error(`Mailpit answered ${response.status}`);
  return response.json();
}

export const countMail = async (to: string, subject: string) => (await findMail(to, subject)).messages.length;

/** Waits for one message, removes it from the mailbox and returns its text. */
export async function takeMail(to: string, subject: string): Promise<string> {
  await expect.poll(() => countMail(to, subject), { message: `"${subject}" to ${to}`, timeout: 30_000 }).toBe(1);
  const [{ ID }] = (await findMail(to, subject)).messages;
  const { Text } = await (await fetch(`${mailUrl}/message/${ID}`)).json();
  await fetch(`${mailUrl}/messages`, { method: "DELETE", body: JSON.stringify({ IDs: [ID] }) });
  return Text;
}

function match(text: string, pattern: RegExp) {
  const found = pattern.exec(text)?.[0];
  if (!found) throw new Error(`${pattern} is not in the message`);
  return found;
}

export const emailCode = async (email: string) =>
  match(await takeMail(email, "Seu código do Imobflix"), /\b\d{6}\b/);
export const whatsAppCode = async (phone: string) =>
  match(await takeMail(`55${phone}@whatsapp.localhost`, "WhatsApp para"), /\b\d{6}\b/);
export const emailLink = async (email: string, subject: string) =>
  match(await takeMail(email, subject), /http:\/\/\S+#token=\S+/);

export function newCpf() {
  const digits = Array.from({ length: 9 }, () => randomInt(10));
  if (new Set(digits).size === 1) digits[0] = (digits[0] + 1) % 10;
  for (const length of [9, 10]) {
    const sum = digits.slice(0, length).reduce((total, digit, index) => total + digit * (length + 1 - index), 0);
    digits.push(((sum * 10) % 11) % 10);
  }
  return digits.join("");
}

export function newCnpj() {
  const digits = [...Array.from({ length: 8 }, () => randomInt(10)), 0, 0, 0, 1];
  for (const length of [12, 13]) {
    const sum = digits.slice(0, length).reduce((total, digit, index) => total + digit * (((length - 1 - index) % 8) + 2), 0);
    digits.push(sum % 11 < 2 ? 0 : 11 - (sum % 11));
  }
  return digits.join("");
}

const totpStep = () => Math.floor(Date.now() / 30_000);

/** RFC 6238 with SHA-1, 6 digits and 30 s: what an authenticator app does. */
export function totp(secret: string, step: number) {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
  const bits = [...secret].map((char) => alphabet.indexOf(char).toString(2).padStart(5, "0")).join("");
  const key = Buffer.from((bits.match(/.{8}/g) ?? []).map((byte) => parseInt(byte, 2)));
  const counter = Buffer.alloc(8);
  counter.writeBigUInt64BE(BigInt(step));
  const hash = createHmac("sha1", key).update(counter).digest();
  const offset = hash[19] & 15;
  return String((hash.readUInt32BE(offset) & 0x7fffffff) % 1_000_000).padStart(6, "0");
}

/** An app code works once, so each call waits for a step not used yet. */
export function authenticator(secret: string) {
  let last = 0;
  return async () => {
    await expect.poll(totpStep, { timeout: 35_000 }).toBeGreaterThan(last);
    last = totpStep();
    return totp(secret, last);
  };
}
