import { screen, waitFor } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it } from "vitest";
import type { Situation } from "@/features/customers/properties/api/use-authorizations";
import { newProfile, savedProfile } from "@/features/profile/components/test-support";
import type { Profile } from "@/features/profile/api/use-profile";
import { flat, renderSignedIn } from "@/features/properties/shared/test-support";
import { server } from "@/test/server";
import { SendProperty } from "./send-property";

let profile: Profile | null;
let situations: Situation[] | null;

beforeEach(() => {
  profile = savedProfile;
  situations = [{ purpose: "sale", standing: "in_force", starts_on: "2026-01-01" }];
  const answer = (data: unknown) => (data ? HttpResponse.json({ data }) : HttpResponse.json({}, { status: 404 }));
  server.use(
    http.get("*/api/profile", () => answer(profile)),
    http.get(`*/api/properties/${flat.id}/authorizations/situation`, () => answer(situations)),
  );
});

async function read() {
  renderSignedIn(<SendProperty property={flat} />, ["property:read"]);
  expect(screen.queryByRole("link")).not.toBeInTheDocument();
  const link = await screen.findByRole("link", { name: "Enviar no WhatsApp (abre em nova aba)" });
  const address = new URL(link.getAttribute("href")!);
  expect(address.origin + address.pathname).toBe("https://wa.me/");
  return { link, last: address.searchParams.get("text")!.split("\n").at(-1) };
}

it("opens WhatsApp without a number, signed with the CRECI, and with nothing to warn", async () => {
  const { link, last } = await read();
  expect(last).toBe("Ana Corretora, CRECI-SP E-123.");
  expect(link).toHaveAttribute("target", "_blank");
  expect(link).toHaveAttribute("rel", "noopener noreferrer");
  expect(link).not.toHaveAttribute("aria-describedby");
  expect(screen.queryByRole("list")).not.toBeInTheDocument();
});

it.each([
  ["there is none", newProfile.public],
  ["it has no state", { ...savedProfile.public, creci: { ...savedProfile.public.creci, state: null } }],
  ["it is suspended", { ...savedProfile.public, creci: { ...savedProfile.public.creci, status: "suspended" } }],
  ["it is of an intern", { ...savedProfile.public, creci: { ...savedProfile.public.creci, type: "intern" } }],
])("sends only the name and says so when, of the CRECI, %s", async (_, own) => {
  profile = { ...savedProfile, public: own };
  const { link, last } = await read();
  expect(last).toMatch(/^Ana [A-Z][a-z]+\.$/);
  expect(link).toHaveAccessibleDescription(expect.stringContaining("O texto vai sem o seu CRECI, porque não há um ativo no seu perfil."));
  expect(screen.getByRole("link", { name: "Conferir CRECI" })).toHaveAttribute("href", "/configuracoes/perfil?etapa=creci");
});

it.each<[string, Situation[], string]>([
  ["none", [{ purpose: "sale", standing: null }], "para venda"],
  ["an expired one", [{ purpose: "sale", standing: "expired" }], "para venda"],
  ["one that did not start", [{ purpose: "sale", standing: "scheduled" }], "para venda"],
  ["only the one to sell", [{ purpose: "sale", standing: "expiring" }, { purpose: "rent", standing: null }], "para locação"],
  ["none of the two", [{ purpose: "sale", standing: "ended" }, { purpose: "rent", standing: null }], "para venda e locação"],
])("warns beside the button, without stopping it, with %s", async (_, rows, purpose) => {
  situations = rows;
  const { link } = await read();
  expect(link).toHaveAccessibleDescription(`Sem autorização em vigor ${purpose}. Confira antes de enviar.`);
});

it("says what it could not read, and still sends", async () => {
  profile = null;
  situations = null;
  const { link, last } = await read();
  expect(last).not.toContain("CRECI");
  await waitFor(() =>
    expect(link).toHaveAccessibleDescription(
      "Não foi possível ler o seu CRECI. O texto vai sem ele. Não foi possível conferir a autorização deste imóvel.",
    ),
  );
});
