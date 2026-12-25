// Creates the WhatsApp instance when there is none. Nothing waits for this service: a slow Evolution never holds a Deploy.
// Only the number of an answer is written: its text has the keys.
const {
  EVOLUTION_GLOBAL_API_KEY, EVOLUTION_API_KEY, EVOLUTION_WEBHOOK_KEY, EVOLUTION_INSTANCE: name, WHATSAPP_GATEWAY: gateway,
  EVOLUTION_META_PHONE_NUMBER_ID: number, EVOLUTION_META_BUSINESS_ID: businessId,
} = process.env;
const FIVE_MINUTES = 5 * 60 * 1000;
const until = Date.now() + FIVE_MINUTES;

function stop(text, code) {
  console.log(text);
  process.exit(code);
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
  if (!Object.hasOwn(kinds, gateway)) stop("WHATSAPP_GATEWAY must be cloud_api or baileys", 1);
  if (gateway === "cloud_api" && !(number && businessId)) {
    stop("to create the instance, set EVOLUTION_META_PHONE_NUMBER_ID and EVOLUTION_META_BUSINESS_ID", 1);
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
    if (found === 200) stop("the instance is there", 0);
    if (found === 401) stop("the instance is there, but EVOLUTION_API_KEY is not its key: no message leaves", 1);
    last = found;
    if (found === 404) {
      const created = await call("create", EVOLUTION_GLOBAL_API_KEY, newInstance());
      if (created === 201) stop("the instance was created", 0);
      if (created === 400 || created === 401) stop(`Evolution refused to create the instance: ${created}`, 1);
      last = created;
    }
  } catch (error) {
    last = error.cause?.code ?? error.name;
  }
  await new Promise((resolve) => setTimeout(resolve, 3000));
}
stop(`Evolution did not answer in 5 minutes: ${last}. The next Deploy tries again`, 1);
