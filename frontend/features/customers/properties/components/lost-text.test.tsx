import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { Activity } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { PropertyPage, type ExtraSection } from "@/features/properties/record/components/property-page";
import { PropertiesWatch } from "@/features/properties/shared/components/properties-watch";
import { flat, list, servePlaces, openRow } from "@/features/properties/shared/test-support";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import { RegistryNumberSection } from "./registry-number-section";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), back: vi.fn(), push: vi.fn() }) }));

const at = `*/api/properties/${flat.id}`;
const everything = ["customer:read", "customer:document", "property:read", "property:write", "property:manage"];
const without = (...gone: string[]) => everything.filter((permission) => !gone.includes(permission));
const extra: ExtraSection[] = [
  {
    id: "matricula",
    title: "Matrícula",
    group: "papers",
    permission: "customer:document",
    hidesItself: true,
    Content: RegistryNumberSection,
  },
];
const lost = "O que você digitou não foi salvo.";
const noAccess = "Você não tem mais acesso aos documentos.";

beforeEach(() => {
  servePlaces();
  server.use(
    http.get(at, () => HttpResponse.json({ data: flat })),
    http.get(`${at}/photos`, () => HttpResponse.json({ data: [], meta: { version: 1 } })),
    http.get(`${at}/history`, () => list([])),
    http.get(`${at}/registry-number`, () => HttpResponse.json({ data: { property_version: flat.version, masked: null } })),
  );
});
afterEach(() => void toast.dismiss());

// The property as the app shows it, with the watch of the layout, which drops what the pages left behind have read.
function open() {
  // The same element, as in the app: showing a hidden page again does not draw it first with what changed meanwhile.
  const page = <PropertyPage id={flat.id} extra={extra} />;
  const ui = (mode: "visible" | "hidden") => (
    <>
      <PropertiesWatch />
      <Activity mode={mode}>
        {page}
      </Activity>
      <Toaster />
    </>
  );
  const { client, rerender } = renderSignedIn(ui("visible"), everything, "individual", true);
  return async function loseBehindThePage(permissions: string[]) {
    rerender(ui("hidden"));
    await act(async () => {
      client.setQueryData(currentUserKey, (user: { workspace: object } | undefined) =>
        user && { ...user, workspace: { ...user.workspace, permissions } },
      );
    });
    rerender(ui("visible"));
    await screen.findByRole("heading", { level: 1, name: flat.title });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    // A second notice would come after the first one.
    await act(() => new Promise((resolve) => setTimeout(resolve, 100)));
  };
}
const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
async function typeNumber(text: string) {
  await openRow(await screen.findByRole("region", { name: "Matrícula" }));
  await press("Informar matrícula");
  const box = await screen.findByLabelText("Número da matrícula");
  if (text) await userEvent.type(box, text);
}
const notices = () => [...document.querySelectorAll("[data-sonner-toast] [data-title]")].map((title) => title.textContent);

it.each([
  ["typed", "12.345", `${noAccess} ${lost}`],
  ["untouched", "", noAccess],
])("says once, with the reason, that the documents are gone on the way back: %s", async (_, text, notice) => {
  const loseBehindThePage = open();
  await typeNumber(text);
  await loseBehindThePage(without("customer:document"));
  expect(notices()).toEqual([notice]);
  expect(screen.getByRole("heading", { level: 1, name: flat.title })).toHaveFocus();
});

it.each([
  ["typed", "12.345", `${noAccess} ${lost}`],
  ["untouched", "", noAccess],
])("says the reason too when the reading of the property left with the permission: %s", async (_, text, notice) => {
  const loseBehindThePage = open();
  await typeNumber(text);
  await loseBehindThePage(without("customer:document", "property:manage"));
  expect(notices()).toEqual([notice]);
});

it("says once that the text is gone when only the reading left", async () => {
  const loseBehindThePage = open();
  await typeNumber("12.345");
  await loseBehindThePage(without("property:manage"));
  expect(notices()).toEqual([lost]);
});

it("does not say that it may have been saved when only the search for a repeated one failed", async () => {
  const save = vi.fn();
  server.use(
    http.post("*/api/properties/matches/registry-number", () => HttpResponse.error()),
    http.put(`${at}/registry-number`, () => {
      save();
      return HttpResponse.error();
    }),
  );
  const loseBehindThePage = open();
  await typeNumber("12.345");
  await press("Salvar");
  await screen.findByRole("alert");
  await loseBehindThePage(without("property:manage"));
  expect(save).not.toHaveBeenCalled();
  expect(notices()).toEqual([lost]);
});

it("says it again for what was typed after the first notice", async () => {
  const loseBehindThePage = open();
  await typeNumber("12.345");
  await loseBehindThePage(without("customer:document"));
  await openRow(await screen.findByRole("region", { name: "Descrição" }));
  await press("Editar Descrição");
  const sheet = await screen.findByRole("dialog", { name: "Editar Descrição" });
  await userEvent.type(within(sheet).getByRole("textbox", { name: "Descrição" }), "Texto digitado");
  await loseBehindThePage(without("customer:document", "property:manage"));
  expect(notices().sort()).toEqual([lost, `${noAccess} ${lost}`]);
});
