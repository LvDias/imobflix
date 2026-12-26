import { createEvent, fireEvent, screen, waitFor } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Profile } from "@/features/profile/api/use-profile";
import { newProfile, savedProfile } from "@/features/profile/components/test-support";
import type { Development, PriceList } from "@/features/properties/developments/api/use-developments";
import { inventado, twoBedrooms } from "@/features/properties/developments/test-support";
import { renderSignedIn } from "@/features/properties/shared/test-support";
import { server } from "@/test/server";
import { SendFloorPlan, SendNotices } from "./send-floor-plan";

const inForce: PriceList = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  starts_on: "2027-01-01",
  ends_on: "2027-01-31",
  state: "in_force",
  can_remove: false,
  saved_at: "2027-01-01T15:00:00Z",
  saved_by: null,
};
let profile: Profile | null;

afterEach(() => void vi.useRealTimers());
beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2027-01-31T15:00:00Z") });
  profile = savedProfile;
  server.use(
    http.get("*/api/profile", () => (profile ? HttpResponse.json({ data: profile }) : HttpResponse.json({}, { status: 404 }))),
  );
});

async function read(change: Partial<Development> = {}) {
  const development = { ...inventado, price_list: inForce, ...change };
  renderSignedIn(
    <>
      <SendNotices development={development} />
      <SendFloorPlan development={development} plan={twoBedrooms} />
    </>,
    ["property:read"],
  );
  expect(screen.queryByRole("link")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: `Enviar no WhatsApp ${twoBedrooms.name}` })).toBeDisabled();
  const link = await screen.findByRole("link", { name: `Enviar no WhatsApp: ${twoBedrooms.name} (abre em nova aba)` });
  const address = new URL(link.getAttribute("href")!);
  expect(address.origin + address.pathname).toBe("https://wa.me/");
  return { link, text: address.searchParams.get("text")! };
}

it("opens WhatsApp without a number, signed with the CRECI, and with nothing to warn", async () => {
  const { link, text } = await read();
  expect(text).toContain("R$ 596.000,00.\nRegistro do empreendimento: R-1 da matrícula 100.\nAna Corretora, CRECI-SP E-123.");
  expect(link).toHaveAttribute("target", "_blank");
  expect(link).toHaveAttribute("rel", "noopener noreferrer");
  expect(link).not.toHaveAttribute("aria-describedby");
  expect(screen.queryByRole("list")).not.toBeInTheDocument();
});

it.each<[string, Partial<Development>, string, string]>([
  [
    "the registration is missing",
    { registration_number: null },
    "Registro",
    "O texto vai sem o registro de incorporação, que falta no cadastro. Confirme com a construtora antes de enviar.",
  ],
  [
    "the price list expired",
    { price_list: { ...inForce, state: "expired" } },
    "R$",
    "O texto vai sem o preço, porque a tabela venceu em 31/01/2027. Confirme com a construtora antes de enviar.",
  ],
])("warns, without stopping it, when %s", async (_, change, absent, notice) => {
  const { link, text } = await read(change);
  expect(text).not.toContain(absent);
  expect(link).toHaveAccessibleDescription(notice);
});

it.each([
  ["there is none", newProfile.public],
  ["it has no state", { ...savedProfile.public, creci: { ...savedProfile.public.creci, state: null } }],
  ["it is suspended", { ...savedProfile.public, creci: { ...savedProfile.public.creci, status: "suspended" } }],
  ["it is cancelled", { ...savedProfile.public, creci: { ...savedProfile.public.creci, status: "cancelled" } }],
  ["it is of an intern", { ...savedProfile.public, creci: { ...savedProfile.public.creci, type: "intern" } }],
])("sends only the name and says so when, of the CRECI, %s", async (_, own) => {
  profile = { ...savedProfile, public: own };
  const { link, text } = await read();
  expect(text.split("\n").at(-1)).toMatch(/^Ana [A-Z][a-z]+\.$/);
  expect(link).toHaveAccessibleDescription(expect.stringContaining("O texto vai sem o seu CRECI, porque não há um ativo no seu perfil."));
  expect(screen.getByRole("link", { name: "Conferir CRECI" })).toHaveAttribute("href", "/configuracoes/perfil?etapa=creci");
});

it("says that it could not read the CRECI, and still sends", async () => {
  profile = null;
  const { link, text } = await read();
  expect(text).not.toContain("CRECI");
  await waitFor(() => expect(link).toHaveAccessibleDescription("Não foi possível ler o seu CRECI. O texto vai sem ele."));
});

const sentText = (link: HTMLElement) => new URL(link.getAttribute("href")!).searchParams.get("text");

it.each([
  ["click", createEvent.click],
  ["press of the middle button", () => new MouseEvent("auxclick", { bubbles: true, button: 1 })],
  ["menu of the link", createEvent.contextMenu],
])("takes the price away on the %s, with the page open since before the list ended", async (_, touch) => {
  const { link, text } = await read();
  expect(text).toContain("R$ 596.000,00.");
  vi.setSystemTime(new Date("2027-02-01T02:59:00Z"));
  fireEvent(link, touch(link));
  expect(sentText(link)).toContain("R$ 596.000,00.");
  expect(link).not.toHaveAttribute("aria-describedby");

  vi.setSystemTime(new Date("2027-02-01T03:00:00Z"));
  fireEvent(link, touch(link));
  expect(sentText(link)).not.toContain("R$");
  expect(link).toHaveAccessibleDescription(
    "O texto vai sem o preço, porque a tabela venceu em 31/01/2027. Confirme com a construtora antes de enviar.",
  );
});

it("takes the price away when the next list started with the page open", async () => {
  const next: PriceList = { ...inForce, id: "0193e0a0-0000-7000-8000-0000000000b2", starts_on: "2027-02-01", ends_on: null, state: "waiting" };
  const { link } = await read({ price_list: { ...inForce, ends_on: null }, next_price_list: next });
  vi.setSystemTime(new Date("2027-02-01T03:00:00Z"));
  fireEvent.click(link);
  expect(sentText(link)).not.toContain("R$");
  expect(link).toHaveAccessibleDescription(
    "O texto vai sem o preço, porque uma tabela nova começou em 01/02/2027. Atualize a página para usar os preços dela.",
  );
});

it("looks at the day again when the person comes back to the page", async () => {
  const { link } = await read();
  vi.setSystemTime(new Date("2027-02-01T03:00:00Z"));
  fireEvent(document, new Event("visibilitychange"));
  await waitFor(() => expect(sentText(link)).not.toContain("R$"));
});
