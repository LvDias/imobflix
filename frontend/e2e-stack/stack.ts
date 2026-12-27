import { execFileSync } from "node:child_process";
import { createHmac, randomInt, randomUUID } from "node:crypto";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { createServer, type AddressInfo } from "node:net";
import { expect } from "@playwright/test";

const port = Number(process.env.WEB_PORT ?? 3400);
export const webUrl = `http://localhost:${port}`;
export const bucketUrl = `http://localhost:${process.env.RUSTFS_PORT ?? port + 3}`;
export const agencyApiUrl = `http://localhost:${process.env.AGENCY_API_PORT ?? port + 6}/api`;
export const listedApiUrl = `http://localhost:${process.env.LISTED_API_PORT ?? port + 7}/api`;
const project = process.env.E2E_PROJECT ?? "imobflix-e2e";
const mailUrl = `http://localhost:${process.env.MAILPIT_UI_PORT ?? port + 5}/api/v1`;

const docker = (...args: string[]) =>
  execFileSync("docker", args, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "pipe"] });

/**
 * Every test signs people up from the same IP, so the daily limits start over before each one.
 * Not the ones of files: they are of a person and of an account, and another test would start them over halfway.
 */
export const resetLimits = () =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-qc",
    // The whole table at once: row by row it could cross with a request that holds the row of the IP.
    "BEGIN; LOCK TABLE auth.rate_limits IN EXCLUSIVE MODE; DELETE FROM auth.rate_limits WHERE scope NOT LIKE 'app.file_uploads%'; COMMIT");

/** Leaves the parts of a purchase as they were saved before each one had its own invoice: the date alone says it. */
export const forgetInvoicesOf = (entryIds: string[]) =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `DELETE FROM finance.invoice_moves WHERE entry_id IN (${entryIds.map((id) => `'${id}'`).join(", ")})`);

/**
 * An API that is killed keeps the photo it had just taken for five minutes, also one of the test beside this one. Twice
 * prepared does no harm: only the first one is recorded.
 */
const releasePhotos = () =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    "UPDATE properties.photos SET next_attempt_at = now() WHERE status = 'preparing' AND next_attempt_at > now()");

/** Starts these APIs of the stack again with other values: a server reads the variables only when it starts. */
function startAgain(services: string[], values: Record<string, string>) {
  const files = ["compose.dev.yml", "compose.e2e.yml", "compose.e2e-agency.yml"].flatMap((file) => ["-f", `../deploy/${file}`]);
  execFileSync(
    "docker",
    ["compose", "-p", project, "--env-file", "../.env.example", ...files, "up", "-d", "--no-deps", "--no-build", "--wait", ...services],
    { env: { ...process.env, ...values }, stdio: ["ignore", "pipe", "pipe"] },
  );
  releasePhotos();
}

/** `api-listed` with the chat open only to these accounts. */
export const openChatTo = (...workspaceIds: string[]) => startAgain(["api-listed"], { CHAT_WORKSPACES: workspaceIds.join(",") });

/**
 * The catalogue between brokers, for these accounts with their CRECI (`GO-12345`). In every API of the stack: one without
 * the list ends the requests of all of them, when it starts and every 5 minutes. So only the project `catalogue` of
 * `playwright.stack.config.ts` may use it, which runs alone. `turnOff` keeps the list, as who runs the site would.
 */
export async function withCatalogue(crecis: Record<string, string>, work: (turnOff: () => void) => Promise<void>) {
  const start = (isOn: boolean, list = "") =>
    startAgain(["api", "api-agency", "api-listed"], { CATALOGUE_ENABLED: String(isOn), CATALOGUE_WORKSPACES: list });
  const list = Object.entries(crecis).map(([workspaceId, creci]) => `${workspaceId}:${creci}`).join(",");
  try {
    start(true, list);
    await work(() => start(false, list));
  } finally {
    start(false);
  }
}

/** As if every request for an address that this account made, and its answer, were this many days older. */
export const passDays = (askerWorkspaceId: string, days: number) =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `BEGIN;
     UPDATE catalogue.address_openings SET opened_on = opened_on - ${days}
       WHERE request_id IN (SELECT id FROM catalogue.address_requests WHERE asker_workspace_id = '${askerWorkspaceId}');
     UPDATE catalogue.address_requests SET asked_at = asked_at - interval '${days} days', expires_at = expires_at - interval '${days} days',
       answered_at = answered_at - interval '${days} days', ended_at = ended_at - interval '${days} days',
       released_until = released_until - ${days} WHERE asker_workspace_id = '${askerWorkspaceId}';
     COMMIT`);

/** What was accepted in this account becomes of another text, as when a new one is published. */
export const publishChatText = (workspaceId: string) =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    ["account_choices", "person_acceptances"]
      .map((table) => `UPDATE assistant.${table} SET text_version = text_version + 1 WHERE workspace_id = '${workspaceId}'`)
      .join("; "));

/** Stores a conversation as the API will, which has no route for it yet. The person asks first, then they take turns. */
export function storeConversation(workspaceId: string, memberId: string, ...texts: string[]) {
  const id = randomUUID();
  const messages = texts.map(
    (text, turn) =>
      `('${randomUUID()}', '${workspaceId}', '${id}', '${turn % 2 ? "assistant" : "person"}', '${text}', now() + interval '${turn} ms')`,
  );
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `INSERT INTO assistant.conversations (id, workspace_id, member_id, created_at, last_message_at)
     VALUES ('${id}', '${workspaceId}', '${memberId}', now(), now() + interval '${texts.length - 1} ms');
     INSERT INTO assistant.messages (id, workspace_id, conversation_id, author, body, created_at) VALUES ${messages.join(", ")}`);
  return id;
}

/** As if the person had been anonymized an hour earlier: the chat takes the last five minutes as after what it read. */
export const anonymizedEarlier = (contactId: string) =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `UPDATE customers.contacts SET anonymized_at = anonymized_at - interval '1 hour' WHERE id = '${contactId}'`);

/** What the chat read now for the conversation, which decides whether it can go on. */
export const linkConversation = (id: string, kind: "contact" | "deal" | "book", recordId: string) =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `INSERT INTO assistant.conversation_records (workspace_id, conversation_id, kind, record_id, read_at)
     SELECT workspace_id, id, '${kind}', '${recordId}', now() FROM assistant.conversations WHERE id = '${id}'`);

/** As if the request had been made long ago: the term to contest is over, and a question waits for more than 15 days. */
export const endContestTerm = (requestId: string) =>
  docker(
    "exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `UPDATE customers.erasure_requests SET contest_until = CURRENT_DATE - 2,
     question_since = question_since - interval '16 days' WHERE id = '${requestId}'`,
  );

/** Runs the script of `suspend-account.md` as the guide does. */
export const changeSuspension = (step: "suspend" | "lift", workspaceId: string) =>
  execFileSync(
    "docker",
    ["exec", "-i", `${project}-postgres-1`, "psql", "-q", "-v", "ON_ERROR_STOP=1", "-v", `step=${step}`, "-v", `account=${workspaceId}`,
      "-U", "imobflix", "-d", "imobflix"],
    { input: readFileSync("../docs/ops/suspend-account.sql"), stdio: ["pipe", "ignore", "pipe"] },
  );

/** Runs the script of `platform-team.md` as the guide does, with what its step 3 finds. */
export function changeTeam(step: "add" | "remove", email: string) {
  const psql = (variables: string[], input: string) =>
    execFileSync(
      "docker",
      ["exec", "-i", `${project}-postgres-1`, "psql", "-qtA", "-v", "ON_ERROR_STOP=1", ...variables.flatMap((variable) => ["-v", variable]),
        "-U", "imobflix", "-d", "imobflix"],
      { input, encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] },
    ).trim();
  const [person, twoSteps] = psql([`email=${email}`],
    "SELECT u.id, t.id FROM auth.users u LEFT JOIN auth.two_factors t ON t.user_id = u.id WHERE u.email = :'email';").split("|");
  const told = psql([`step=${step}`, `person=${person}`, `two_steps=${step === "add" ? twoSteps : ""}`],
    readFileSync("../docs/ops/platform-team.sql", "utf8"));
  expect(told).toContain(`${step === "add" ? "added" : "removed"}|${person}|`);
}

/** An account whose owner is gone, which cannot happen: storing a lead of its site form there is an error of the server. */
export const removeOwner = (workspaceId: string) =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `UPDATE auth.members SET deleted_at = now() WHERE workspace_id = '${workspaceId}' AND role = 'owner'`);

/** Runs one more API while the work lasts, like that of the web but for `args`. Its warnings are shown when the work fails. */
async function withOneMoreApi(args: string[], work: (id: string) => Promise<void>) {
  const [{ Config }] = JSON.parse(docker("inspect", `${project}-api-1`));
  const environment = (Config.Env as string[]).flatMap((entry) => ["-e", entry]);
  const id = docker("run", "-d", "--network", `${project}_default`, ...environment, ...args, Config.Image).trim();
  try {
    await work(id);
  } catch (error) {
    const lines = logsOf(id).trimEnd().split("\n");
    const problems = lines.filter((line) => /\b(WARN|ERROR)\b|panicked/.test(line));
    console.log(["The API started for this test said:", ...problems.slice(-40), "and at the end:", ...lines.slice(-5)].join("\n"));
    throw error;
  } finally {
    docker("rm", "-fv", id);
    releasePhotos();
  }
}

/**
 * Each API applies the erasures due as it starts, and then only every hour. It does so for every account, also the ones
 * of the test beside this one.
 */
export const withErasuresApplied = (work: () => Promise<void>) => withOneMoreApi([], work);

/** An API with these versions of the terms, over the same database: whoever signed up on that of the web accepted none. */
export const withTerms = (versions: string, work: (apiUrl: string) => Promise<void>) =>
  withOneMoreApi(["-e", `TERMS_VERSIONS=${versions}`, "-p", "127.0.0.1::8080"], async (id) => {
    // The host of the site, and only another port: the browser sends the cookies of the session there.
    const apiUrl = `http://${new URL(webUrl).hostname}:${docker("port", id, "8080/tcp").trim().split(":").pop()}/api`;
    const answers = () => fetch(`${apiUrl}/health`).then(({ status }) => status, () => 0);
    await expect.poll(answers, { timeout: 30_000 }).toBe(200);
    await work(apiUrl);
  });

/** Removes it also when it did not start, which `docker run` would leave behind. */
async function withContainer(args: string[], work: (id: string) => Promise<void>) {
  const id = docker("create", "--network", `${project}_default`, ...args).trim();
  try {
    docker("start", id);
    await work(id);
  } finally {
    docker("rm", "-fv", id);
  }
}

const ipOf = (id: string) => docker("inspect", "-f", "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}", id).trim();

/**
 * One more API with these switches, which a server reads when it starts, pages of its own, because they ask the API that
 * their own server knows, and a Caddy like that of the stack in front of the two: one address, as in production. The
 * browser sends it the session of the stack, since the cookies of localhost are of every port.
 */
async function withServers(switches: string[], work: (url: string) => Promise<void>) {
  // The API and the pages are told the address when they start. Held until Caddy takes it, so that nobody else does.
  const held = createServer().listen(0, "127.0.0.1");
  try {
    await once(held, "listening");
    const { port: free } = held.address() as AddressInfo;
    const url = `http://localhost:${free}`;
    const name = `servers-${randomUUID()}`;
    // The addresses that Docker gives in `compose.e2e.yml`, of this Caddy and of these pages. Never the one of the visitor.
    const ofApi = ["-e", `WEB_URL=${url}`, "-e", "TRUSTED_PROXIES=10.231.78.128/25", "--network-alias", name];
    await withOneMoreApi([...switches, ...ofApi], async (api) => {
      const [web, caddy] = JSON.parse(docker("inspect", `${project}-web-1`, `${project}-caddy-1`)) as { Config: { Env: string[]; Image: string } }[];
      const like = ({ Config }: typeof web, ...args: string[]) => [...Config.Env.flatMap((entry) => ["-e", entry]), ...args, Config.Image];
      await withContainer(like(web, "-e", `WEB_URL=${url}`, "-e", `API_INTERNAL_URL=http://${name}:8080`), async (pages) => {
        // The names that the Caddyfile has are of the stack in the network, and the file of hosts comes first.
        const hosts = ["--add-host", `imobflix-api:${ipOf(api)}`, "--add-host", `imobflix-web:${ipOf(pages)}`];
        held.close();
        await once(held, "close");
        await withContainer(like(caddy, "--volumes-from", `${project}-caddy-1:ro`, ...hosts, "-p", `127.0.0.1:${free}:80`), async () => {
          const answers = (path: string) => fetch(url + path).then(({ status }) => status, () => 0);
          await expect.poll(() => answers("/api/health"), { timeout: 30_000 }).toBe(200);
          await expect.poll(() => answers("/entrar"), { timeout: 30_000 }).toBe(200);
          await work(url);
        });
      });
    });
  } finally {
    if (held.listening) held.close();
  }
}

/** The public sites only for this account. */
export const withSite = (workspaceId: string, work: (url: string) => Promise<void>) =>
  withServers(["-e", "BROKER_SITES_ENABLED=true", "-e", `BROKER_SITES_WORKSPACES=${workspaceId}`], work);

/** The check of the CRECI only for this account, and the area of the team. */
export const withCreciReview = (workspaceId: string, work: (url: string) => Promise<void>) =>
  withServers(["-e", "CRECI_REVIEW_ENABLED=true", "-e", `CRECI_REVIEW_WORKSPACES=${workspaceId}`], work);

/** The two together, with the sites of every broker of the stack whom the team checked. Only this account asks for the check. */
export const withCheckedSites = (workspaceId: string, work: (url: string) => Promise<void>) =>
  withServers(
    ["-e", "BROKER_SITES_ENABLED=true", "-e", "BROKER_SITES_WORKSPACES=*", "-e", "CRECI_REVIEW_ENABLED=true",
      "-e", `CRECI_REVIEW_WORKSPACES=${workspaceId}`],
    work,
  );

/** Starts the routines until it holds: two of them run side by side, and one may need what the other just did. */
export const routinesUntil = (holds: () => Promise<boolean>) =>
  expect(() => withErasuresApplied(() => expect.poll(holds, { timeout: 30_000 }).toBe(true))).toPass({ timeout: 120_000 });

/** What became of the copy of each property of a departure. Without a line, it was not copied. No route tells it. */
export const propertyCopies = (departureId: string): Record<string, "waiting" | "arrived" | "erased"> =>
  JSON.parse(docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-tAc",
    `SELECT coalesce(json_object_agg(property_id, CASE WHEN arrived_at IS NOT NULL THEN 'arrived'
     WHEN erased_at IS NOT NULL THEN 'erased' ELSE 'waiting' END), '{}')
     FROM properties.departure_packages WHERE departure_id = '${departureId}'`));

/** A rental of a property that already left, which no page can end. */
export const endRental = (rentalId: string) =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `UPDATE properties.rentals SET ended_on = (now() AT TIME ZONE 'America/Sao_Paulo')::date WHERE id = '${rentalId}'`);

/** Who left can be told again now: a routine books the e-mail before it sends it, and then nobody tries for 5 minutes. */
export const tellAgain = (departureId: string) =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `UPDATE customers.departures SET next_tell_at = NULL WHERE id = '${departureId}'`);

/** The last day of a hold was yesterday: the routine of the next API to start ends it. */
export const endHoldTerm = (departureId: string, dealId: string) =>
  docker(
    "exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `UPDATE customers.departure_deals SET held_until = (now() AT TIME ZONE 'America/Sao_Paulo')::date - 1
     WHERE departure_id = '${departureId}' AND deal_id = '${dealId}'`,
  );

export const databaseDump = () =>
  docker("exec", `${project}-postgres-1`, "pg_dump", "-U", "imobflix", "--data-only", "--inserts", "imobflix");

/** The 24 hours of the preview of a statement are over. */
export const expirePreview = (id: string) =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `UPDATE finance.statement_imports SET expires_at = now() - interval '1 minute' WHERE id = '${id}'`);

const literal = (text: string) => `'${text.replaceAll("'", "''")}'`;

/** A house of an agency, also with its key off. Its owner is the customer. */
export function storeAgencyProperty(
  workspaceId: string,
  number: number,
  { belongs_to, captor, owner, title, street, notes }: Record<"belongs_to" | "captor" | "owner" | "title" | "street" | "notes", string>,
) {
  const id = randomUUID();
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `BEGIN;
     INSERT INTO properties.code_counters VALUES ('${workspaceId}', ${number})
       ON CONFLICT (workspace_id) DO UPDATE SET last_number = EXCLUDED.last_number;
     INSERT INTO properties.properties (id, workspace_id, action_id, code_number, registered_by_member_id, purpose, category, status, title,
       title_is_manual, sale_price_cents, guarantees, state, city, district, street, street_number, reference_points, private_notes,
       version, created_at, updated_at, belongs_to, captor_member_id)
     VALUES ('${id}', '${workspaceId}', '${randomUUID()}', ${number}, '${captor}', 'sale', 'house', 'available', ${literal(title)},
       true, 50000000, '{}', 'GO', 'Goiânia', 'Centro', ${literal(street)}, '10', '{}', ${literal(notes)},
       1, now(), now(), '${belongs_to}', '${captor}');
     INSERT INTO properties.owners VALUES ('${workspaceId}', '${id}', '${owner}', '${captor}', now());
     INSERT INTO properties.history (id, workspace_id, property_id, kind, sections, changed_by_member_id, changed_at)
     VALUES ('${randomUUID()}', '${workspaceId}', '${id}', 'registered', '{}', '${captor}', now());
     COMMIT`);
  return id;
}

/** As if the availability of the floor plan had been checked 30 days ago. */
export const checkedLongAgo = (floorPlanId: string) =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `UPDATE properties.floor_plans SET checked_on = checked_on - 30 WHERE id = '${floorPlanId}'`);

/** The 7 days of an invitation are over. */
export const expireInvitation = (id: string) =>
  docker("exec", `${project}-postgres-1`, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qc",
    `UPDATE auth.invitations SET expires_at = now() - interval '1 minute' WHERE id = '${id}'`);

const logsOf = (container: string) =>
  execFileSync("sh", ["-c", `docker logs ${container} 2>&1`], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });

export const serviceLogs = (service: string) => logsOf(`${project}-${service}-1`);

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
  match(await takeMail(email, "Código para confirmar seu"), /\b\d{6}\b/);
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
