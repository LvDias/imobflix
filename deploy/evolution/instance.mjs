// Creates the WhatsApp instance when there is none. Nothing waits for this service: a slow Evolution never holds a Deploy.
// Only the number of an answer is written: its text has the keys.
// It always ends with 0: without the instance only the messages by WhatsApp stop, and that is no reason to fail a Deploy.
const {
  EVOLUTION_GLOBAL_API_KEY, EVOLUTION_API_KEY, EVOLUTION_WEBHOOK_KEY, EVOLUTION_INSTANCE: name, WHATSAPP_GATEWAY: gateway,
  EVOLUTION_META_PHONE_NUMBER_ID: number, EVOLUTION_META_BUSINESS_ID: businessId,
} = process.env;
const FIVE_MINUTES = 5 * 60 * 1000;
const until = Date.now() + FIVE_MINUTES;

function done(text) {
  console.log(`WhatsApp instance ready: ${text}`);
  process.exit(0);
}

function fail(text) {
  console.log(`ERROR, NO WHATSAPP MESSAGE LEAVES: ${text}`);
  process.exit(0);
}

async function call(path, key, body) {
  const response = await fetch(`http://imobflix-evolution:8080/instance/${path}`, {
    method: body ? "POST" : "GET",
    headers: { apikey: key, "Content-Type": "application/json" },
    body: body && JSON.stringify(body),
    signal: AbortSignal.timeout(30_000),
  });
  await response.arrayBuffer();
  return response.status;
}

function newInstance() {
  const kinds = {
    cloud_api: { integration: "WHATSAPP-BUSINESS", number, businessId, events: ["MESSAGES_UPDATE"] },
    baileys: { integration: "WHATSAPP-BAILEYS", events: ["MESSAGES_UPDATE", "CONNECTION_UPDATE"] },
  };
  if (!Object.hasOwn(kinds, gateway)) fail("WHATSAPP_GATEWAY must be cloud_api or baileys");
  if (gateway === "cloud_api" && !(number && businessId)) {
    fail("to create the instance, set EVOLUTION_META_PHONE_NUMBER_ID and EVOLUTION_META_BUSINESS_ID");
  }
  const { events, ...kind } = kinds[gateway];
  return {
    ...kind,
    instanceName: name,
    token: EVOLUTION_API_KEY,
    qrcode: false,
    webhook: {
      enabled: true,
      url: "http://imobflix-api:8080/api/webhooks/evolution",
      headers: { jwt_key: EVOLUTION_WEBHOOK_KEY },
      byEvents: false,
      base64: false,
      events,
    },
  };
}

let last = "no answer";
while (Date.now() < until) {
  try {
    // With the key of the instance, Evolution also tells whether it is still the one of the panel.
    const found = await call(`connectionState/${encodeURIComponent(name)}`, EVOLUTION_API_KEY);
    if (found === 200) done("it was there");
    if (found === 401) fail("the instance is there, but EVOLUTION_API_KEY is not its key");
    last = found;
    if (found === 404) {
      const created = await call("create", EVOLUTION_GLOBAL_API_KEY, newInstance());
      if (created === 201) done("created now");
      if (created === 400 || created === 401) fail(`Evolution refused to create the instance: ${created}`);
      last = created;
    }
  } catch (error) {
    last = error.cause?.code ?? error.name;
  }
  await new Promise((resolve) => setTimeout(resolve, 3000));
}
fail(`Evolution did not answer in 5 minutes: ${last}. The next Deploy tries again`);
