import { act, screen, waitFor } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { CreateDeal, DealCounts, PropertyDeals } from "@/features/customers/board/components/property-deals";
import { AuthorizationSection } from "@/features/customers/properties/components/authorization-section";
import { savedProfile } from "@/features/profile/components/test-support";
import { PropertyPage } from "@/features/properties/record/components/property-page";
import { propertyKey, type Property } from "@/features/properties/shared/api/use-properties";
import { broker, flat, flatOverview, list, refuse, renderSignedIn, servePlaces, teamListing } from "@/features/properties/shared/test-support";
import { server } from "@/test/server";
import { SendProperty } from "./send-property";
import { TopReadings } from "./top-readings";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), back: vi.fn(), push: vi.fn() }) }));

const at = `*/api/properties/${flat.id}`;
const deals = { Create: CreateDeal, CreateOfTeam: CreateDeal, OfTeam: PropertyDeals, Counts: DealCounts };
const seesDeals = [...broker, "customer:read"];
const unauthorized = "Sem autorização em vigor para venda. Confira antes de enviar.";
const closedDeal = "Este imóvel tem um negócio fechado.";
const title = () => screen.findByRole("heading", { level: 1, name: flat.title });
const photo = {
  ...{ id: "foto-1", is_cover: true, status: "ready", caption: null, created_at: flat.created_at },
  versions: [{ width: 640, height: 480, url: "https://fotos.example/1" }],
};
// The empty box that stands for the photos.
const place = () => document.querySelector("div.bg-muted.h-44");
const rows = () => screen.queryByRole("button", { name: "Abrir tudo" });

let property: Property;
let asked: string[];
let photos: unknown[];
let hold: Partial<Record<"property" | "profile" | "situation" | "deals" | "photos", Promise<unknown>>>;
let situation: () => Response;

const standings = (each: Record<string, string | null>) =>
  HttpResponse.json({ data: Object.entries(each).map(([purpose, standing]) => ({ purpose, standing })) });

function held() {
  let letGo = () => {};
  const wait = new Promise<void>((resolve) => (letGo = resolve));
  return { wait, letGo: () => letGo() };
}

beforeEach(() => {
  property = flat;
  asked = [];
  hold = {};
  photos = [];
  situation = () => standings({ sale: null });
  servePlaces();
  server.use(
    http.get(at, async () => {
      asked.push("property");
      await hold.property;
      return HttpResponse.json({ data: property });
    }),
    http.get(`${at}/photos`, async () => {
      asked.push("photos");
      await hold.photos;
      return HttpResponse.json({ data: photos, meta: { version: 1 } });
    }),
    http.get(`${at}/history`, () => list([])),
    http.get("*/api/profile", async () => {
      await hold.profile;
      return HttpResponse.json({ data: savedProfile });
    }),
    http.get(`${at}/authorizations/situation`, async () => {
      asked.push("situation");
      const answered = situation();
      await hold.situation;
      return answered;
    }),
    http.get("*/api/deals", async () => {
      asked.push("deals");
      await hold.deals;
      return HttpResponse.json({
        data: [],
        meta: { page: 1, per_page: 5, total: 1 },
        counts: { open: 0, closed: 1 },
      });
    }),
  );
});

const open = (permissions = seesDeals) =>
  renderSignedIn(<PropertyPage id={flat.id} deals={deals} Send={SendProperty} TopReadings={TopReadings} />, permissions);

const wait = (ms: number) => act(() => new Promise((resolve) => setTimeout(resolve, ms)));

const change = (client: ReturnType<typeof open>["client"], changed: Partial<Property>) => {
  property = { ...property, version: property.version + 1, ...changed };
  return act(() => client.invalidateQueries({ queryKey: propertyKey(flat.id), exact: true }));
};
const count = (what: string) => asked.filter((one) => one === what).length;

describe("the rest of the record waits for the notices above it", () => {
  it("asks for them together with the property, once, and shows all at once when they came", async () => {
    const [record, situation, counts, list] = [held(), held(), held(), held()];
    hold = { property: record.wait, situation: situation.wait, deals: counts.wait, photos: list.wait };
    open();
    await waitFor(() => expect([...asked].sort()).toEqual(["deals", "photos", "property", "situation"]));
    record.letGo();
    await title();
    expect(rows()).toBeNull();
    situation.letGo();
    expect(await screen.findByText(unauthorized)).toBeInTheDocument();
    expect(rows()).toBeNull();
    counts.letGo();
    await wait(50);
    expect(rows()).toBeNull();
    list.letGo();
    await waitFor(() => expect(rows()).toBeInTheDocument());
    expect(screen.getByText(closedDeal)).toBeInTheDocument();
    await wait(50);
    expect([...asked].sort()).toEqual(["deals", "photos", "property", "situation"]);
  });

  it.each(["situation", "deals", "photos", "profile"] as const)("waits for the %s alone", async (what) => {
    const one = held();
    hold = { [what]: one.wait };
    open();
    await title();
    await wait(400);
    expect(rows()).toBeNull();
    one.letGo();
    await waitFor(() => expect(rows()).toBeInTheDocument(), { timeout: 400 });
  });

  it.each([
    ["the authorization", `${at}/authorizations/situation`, "Não foi possível conferir a autorização deste imóvel."],
    ["the deals", "*/api/deals", unauthorized],
    ["the photos", `${at}/photos`, closedDeal],
  ])("does not wait for %s when it fails", async (_, path, notice) => {
    server.use(http.get(path, () => refuse(500)));
    open();
    await title();
    await waitFor(() => expect(rows()).toBeInTheDocument(), { timeout: 700 });
    expect(screen.getByText(notice)).toBeInTheDocument();
    expect(place()).toBeNull();
  });

  it.each([
    ["to who edits, the way to put them", true],
    ["to who only reads, nothing", false],
  ])("without photos shows %s", async (_, canEdit) => {
    open(canEdit ? seesDeals : ["property:read", "customer:read"]);
    await waitFor(() => expect(rows()).toBeInTheDocument());
    expect(screen.queryAllByRole("button", { name: "Pôr fotos" })).toHaveLength(canEdit ? 1 : 0);
    expect(place()).toBeNull();
  });

  it("with photos shows them together with the rows", async () => {
    photos = [photo];
    open();
    await waitFor(() => expect(rows()).toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Ver 1 foto" })).toBeInTheDocument();
  });

  it.each([
    ["come to it", [photo], "Ver 1 foto"],
    ["are none, and it leaves", [], "Pôr fotos"],
  ])("keeps the place of the photos that take longer than the wait, until they %s", async (_, answer, name) => {
    const list = held();
    hold = { photos: list.wait };
    photos = answer;
    open();
    await title();
    expect(place()).toBeNull();
    await waitFor(() => expect(rows()).toBeInTheDocument(), { timeout: 1_400 });
    expect(place()).toBeInTheDocument();
    list.letGo();
    expect(await screen.findByRole("button", { name })).toBeInTheDocument();
    expect(place()).toBeNull();
  });

  it("waits for one second at most, and the notice that comes later shows as it comes", async () => {
    const [situation, counts] = [held(), held()];
    hold = { situation: situation.wait, deals: counts.wait };
    open();
    await title();
    await wait(800);
    expect(rows()).toBeNull();
    await waitFor(() => expect(rows()).toBeInTheDocument(), { timeout: 600 });
    expect(screen.queryByText(closedDeal)).not.toBeInTheDocument();
    situation.letGo();
    counts.letGo();
    expect(await screen.findByText(unauthorized)).toBeInTheDocument();
    expect(await screen.findByText(closedDeal)).toBeInTheDocument();
    expect(rows()).toBeInTheDocument();
  });

  it("counts the second from when the property comes, and only once", async () => {
    const [record, situation] = [held(), held()];
    hold = { property: record.wait, situation: situation.wait };
    const { client } = open();
    await wait(1_100);
    record.letGo();
    await title();
    for (const bathrooms of [3, 4]) {
      await wait(300);
      await change(client, { bathrooms });
    }
    expect(rows()).toBeNull();
    await waitFor(() => expect(rows()).toBeInTheDocument(), { timeout: 700 });
    situation.letGo();
  });

  it("does not wait for the deals that the person may not see, nor ask for them", async () => {
    open(broker);
    await title();
    await waitFor(() => expect(rows()).toBeInTheDocument(), { timeout: 700 });
    expect(asked).not.toContain("deals");
  });

  it.each<[string, Partial<Property>]>([
    ["sold", { status: "sold" }],
    ["with its data erased", { anonymized_at: "2026-12-20T15:00:00Z" }],
  ])("does not wait for what a property %s does not say", async (_, change) => {
    property = { ...flat, ...change };
    const both = held();
    hold = { situation: both.wait, deals: both.wait };
    open();
    await title();
    await waitFor(() => expect(rows()).toBeInTheDocument(), { timeout: 700 });
    both.letGo();
  });

  it("never goes away again when everything is read again, and a new version reads the authorization", async () => {
    const { client } = open();
    await waitFor(() => expect(rows()).toBeInTheDocument());
    const [record, again] = [held(), held()];
    hold = { property: record.wait, situation: again.wait, deals: again.wait };
    property = { ...flat, version: flat.version + 1, purpose: "sale_and_rent" };
    asked = [];
    let left = 0;
    const watcher = new MutationObserver(() => void (rows() ?? left++));
    watcher.observe(document.body, { childList: true, subtree: true });
    void client.invalidateQueries({ queryKey: propertyKey(flat.id), exact: true });
    await waitFor(() => expect(asked).toEqual(["property"]));
    await wait(100);
    expect(rows()).toBeInTheDocument();
    record.letGo();
    await waitFor(() => expect(asked).toEqual(["property", "situation"]));
    void client.invalidateQueries();
    await wait(300);
    again.letGo();
    await wait(100);
    watcher.disconnect();
    expect(left).toBe(0);
  });

  it("in an agency, asks for none of them for a colleague who sees only the overview", async () => {
    server.use(http.get(`${at}/overview`, () => HttpResponse.json({ data: { ...flatOverview, listing: teamListing } })));
    renderSignedIn(
      <PropertyPage id={flat.id} deals={deals} Send={SendProperty} TopReadings={TopReadings} />,
      ["property:read"],
      true,
      false,
      "agency",
    );
    await title();
    await wait(200);
    expect(asked).toEqual([]);
  });
});

describe("the situation of the authorization is the one of the property on the screen", () => {
  const link = () => screen.findByRole("link", { name: /^Enviar no WhatsApp/ });
  const noRent = "Sem autorização em vigor para locação. Confira antes de enviar.";

  beforeEach(() => {
    situation = () => standings({ sale: "in_force" });
  });

  it("is asked for again, once, when the property changes", async () => {
    const { client } = open();
    await link();
    situation = () => standings({ sale: "in_force", rent: null });
    await change(client, { purpose: "sale_and_rent" });
    expect(await screen.findByText(noRent)).toBeInTheDocument();
    expect(count("situation")).toBe(2);
  });

  it("is not asked for again by the block that comes with the rows", async () => {
    const authorization = { id: "autorizacao", title: "Autorização", group: "papers", Content: AuthorizationSection } as const;
    renderSignedIn(<PropertyPage id={flat.id} extra={[authorization]} Send={SendProperty} TopReadings={TopReadings} />);
    await waitFor(() => expect(screen.getByRole("region", { name: "Autorização" })).toBeInTheDocument());
    await wait(200);
    expect(count("situation")).toBe(1);
  });

  it("is not known when the new reading fails", async () => {
    const { client } = open();
    await link();
    situation = () => refuse(500);
    await change(client, { purpose: "sale_and_rent" });
    expect(await screen.findByText("Não foi possível conferir a autorização deste imóvel.")).toBeInTheDocument();
  });

  it("does not come from a reading asked for before the change", async () => {
    const { client } = open();
    await link();
    const old = held();
    hold = { situation: old.wait };
    void client.invalidateQueries({ queryKey: ["customers", "property-authorizations"] });
    await waitFor(() => expect(count("situation")).toBe(2));
    hold = {};
    situation = () => standings({ sale: "in_force", rent: null });
    await change(client, { purpose: "sale_and_rent" });
    expect(await screen.findByText(noRent)).toBeInTheDocument();
    old.letGo();
    await wait(100);
    expect(screen.getByText(noRent)).toBeInTheDocument();
    expect(count("situation")).toBe(3);
  });

  it("does not come from the early reading of a property that took too long", async () => {
    const record = held();
    hold = { property: record.wait };
    open();
    await waitFor(() => expect(count("situation")).toBe(1));
    await wait(2_300);
    situation = () => standings({ sale: null });
    record.letGo();
    expect(await screen.findByText(unauthorized)).toBeInTheDocument();
    expect(count("situation")).toBe(2);
  });

  it("is not asked for when the data of the property was erased, but for the first time", async () => {
    const { client } = open();
    await link();
    await change(client, { anonymized_at: "2026-12-20T15:00:00Z" });
    await wait(200);
    expect(count("situation")).toBe(1);
  });

  it("is asked for only once in one that opens already erased", async () => {
    property = { ...flat, anonymized_at: "2026-12-20T15:00:00Z" };
    open();
    await waitFor(() => expect(rows()).toBeInTheDocument());
    await wait(200);
    expect(count("situation")).toBe(1);
  });
});
