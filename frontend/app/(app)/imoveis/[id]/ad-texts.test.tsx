import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { changeNotSaved } from "@/components/shared/messages";
import { RecordRows } from "@/components/shared/record-rows";
import { Toaster } from "@/components/ui/sonner";
import { savedProfile } from "@/features/profile/components/test-support";
import { propertyKey, useProperty } from "@/features/properties/shared/api/use-properties";
import { broker, flat, openRow, refuse, renderSignedIn } from "@/features/properties/shared/test-support";
import { textToSend } from "@/features/properties/shared/text-to-send";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import { AdTexts } from "./ad-texts";

type Schemas = components["schemas"];

const at = `*/api/properties/${flat.id}/ad-texts`;
const portal: Schemas["PropertyAdTextDto"] = {
  channel: "portal",
  text: "Apartamento inventado.\nAna Corretora, CRECI-SP E-123.",
  version: 2,
  has_changed_property: false,
  warnings: [],
};
const start = textToSend(flat, "Ana Corretora, CRECI-SP E-123");

let saved: Schemas["PropertyAdTextsDto"];
let property: Schemas["PropertyDto"];
let asked: number;
let sent: { channel: unknown; body: Schemas["SavePropertyAdTextBody"] }[];

beforeEach(() => {
  saved = { source_hash: "a".repeat(64), texts: [] };
  property = flat;
  asked = 0;
  sent = [];
  server.use(
    http.get("*/api/profile", () => HttpResponse.json({ data: savedProfile })),
    http.get(`*/api/properties/${flat.id}`, () => HttpResponse.json({ data: property })),
    http.get(at, () => {
      asked += 1;
      return HttpResponse.json({ data: saved });
    }),
    http.put<{ channel: string }, Schemas["SavePropertyAdTextBody"]>(`${at}/:channel`, async ({ params, request }) => {
      const body = await request.json();
      sent.push({ channel: params.channel, body });
      const before = saved.texts[0];
      if (before?.text === body.text && body.source_hash === saved.source_hash) return HttpResponse.json({ data: saved });
      if ((before?.version ?? 0) !== body.version) return refuse(409, "Mudou", null, "conflict");
      const text = { ...portal, channel: "portal" as const, text: body.text, version: body.version + 1 };
      saved = { ...saved, texts: [text] };
      return HttpResponse.json({ data: saved });
    }),
  );
});

// The page is who reads the property.
function Page() {
  const { data } = useProperty(flat.id);
  return data ? <AdTexts id="textos-do-anuncio" title="Textos do anúncio" property={data} /> : null;
}

function show({ permissions = broker, isOn = true }: { permissions?: string[]; isOn?: boolean } = {}) {
  const shown = renderSignedIn(
    <>
      <RecordRows>
        <Page />
      </RecordRows>
      <Toaster />
    </>,
    permissions,
  );
  if (isOn) {
    act(() => {
      shown.client.setQueryData<Schemas["CurrentUserDto"]>(currentUserKey, (user) => user && { ...user, ad_texts_enabled: true });
    });
  }
  return shown;
}

const row = async () => openRow(await screen.findByRole("region", { name: "Textos do anúncio" }));
const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
const sheet = () => screen.findByRole("dialog", { name: "Texto do anúncio: Portal" });
const field = () => screen.getByRole<HTMLTextAreaElement>("textbox", { name: "Texto para Portal" });

it("does not exist, nor is asked for, while it is off", async () => {
  show({ isOn: false });
  await act(() => delay(20));
  expect(screen.queryByRole("region", { name: "Textos do anúncio" })).not.toBeInTheDocument();
  expect(asked).toBe(0);
});

it("starts from the data of the property, signed, and saves only when asked", async () => {
  show();
  await row();
  await press("Criar texto para Portal");
  await sheet();
  expect(field()).toHaveValue(start);
  expect(field()).toHaveAccessibleDescription(`${[...start].length} de 3.000 caracteres`);
  expect(sent).toEqual([]);

  await userEvent.click(field());
  await userEvent.paste(" Sol 😀");
  expect(field()).toHaveAccessibleDescription(`${[...start].length + 6} de 3.000 caracteres`);
  await press("Começar de novo com os dados do imóvel");
  expect(field()).toHaveValue(start);
  await press("Desfazer");
  expect(field()).toHaveValue(`${start} Sol 😀`);
  // What is typed on the new start is not lost with it.
  await press("Começar de novo com os dados do imóvel");
  await userEvent.type(field(), "!");
  expect(screen.queryByRole("button", { name: "Desfazer" })).not.toBeInTheDocument();
  await press("Começar de novo com os dados do imóvel");
  await press("Desfazer");
  expect(field()).toHaveValue(`${start}!`);
  await press("Salvar");
  expect(await screen.findByText("Texto salvo.")).toBeInTheDocument();
  expect(sent).toEqual([
    { channel: "portal", body: { version: 0, source_hash: "a".repeat(64), text: `${start}!` } },
  ]);
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(screen.getByRole("button", { name: "Copiar texto do portal" })).toBeInTheDocument();
});

it("sends neither an empty text nor one over the limit", async () => {
  show();
  await row();
  await press("Criar texto para Portal");
  await sheet();
  await userEvent.clear(field());
  await press("Salvar");
  await waitFor(() => expect(field()).toHaveAccessibleDescription(expect.stringContaining("Escreva o texto.")));
  await userEvent.click(field());
  await userEvent.paste("ã".repeat(3_001));
  expect(field()).toHaveAccessibleDescription("Use no máximo 3.000 caracteres. 3.001 de 3.000 caracteres");
  await press("Salvar");
  await act(() => delay(20));
  expect(sent).toEqual([]);
});

it("shows what to check without stopping the copy, also in the closed row", async () => {
  const warning = "Falta o número do seu CRECI. Ele é obrigatório em todo anúncio.";
  saved.texts = [{ ...portal, has_changed_property: true, warnings: [warning] }];
  const user = userEvent.setup();
  const write = vi.spyOn(navigator.clipboard, "writeText").mockClear();
  show();
  const region = await screen.findByRole("region", { name: "Textos do anúncio" });
  await within(region).findByText("O imóvel mudou");
  await openRow(region);
  const said = within(region).getAllByRole("listitem");
  expect(said.map((item) => item.textContent)).toEqual([
    "O imóvel mudou depois deste texto. Confira antes de copiar.",
    warning,
  ]);
  await user.click(screen.getByRole("button", { name: "Copiar texto do portal" }));
  expect(write).toHaveBeenCalledWith(portal.text);
  expect(await screen.findByRole("button", { name: "Copiado" })).toBeInTheDocument();

  write.mockRejectedValueOnce(new Error("refused"));
  await user.click(screen.getByRole("button", { name: "Copiado" }));
  expect(await screen.findByText("Não foi possível copiar. Selecione o texto e copie.")).toBeInTheDocument();
  expect(within(region).getByText(/^Apartamento inventado\./)).toBeInTheDocument();
});

// Safari on an iPhone refuses what is written after anything else was waited for.
it("copies inside the touch itself", async () => {
  saved.texts = [portal];
  userEvent.setup();
  const write = vi.spyOn(navigator.clipboard, "writeText").mockClear();
  show();
  await row();
  const button = await screen.findByRole("button", { name: "Copiar texto do portal" });
  let wasWritten = false;
  await act(async () => {
    button.click();
    wasWritten = write.mock.calls.length === 1;
  });
  expect(wasWritten).toBe(true);
});

it("keeps what was typed when another tab saved first, and shows what is there now", async () => {
  saved.texts = [portal];
  show();
  await row();
  await press("Editar texto: Portal");
  await sheet();
  await userEvent.clear(field());
  await userEvent.type(field(), "O meu texto");
  saved = { source_hash: "b".repeat(64), texts: [{ ...portal, text: "O da outra aba", version: 3 }] };
  server.use(http.put(`${at}/portal`, () => refuse(409, "Mudou", null, "conflict"), { once: true }));
  await press("Salvar");
  await press("Recarregar");
  const dialog = await sheet();
  expect(await within(dialog).findByText("O da outra aba")).toBeInTheDocument();
  expect(field()).toHaveValue("O meu texto");
  await press("Salvar");
  await waitFor(() =>
    expect(sent).toEqual([{ channel: "portal", body: { version: 3, source_hash: "b".repeat(64), text: "O meu texto" } }]),
  );
});

it("sends the same again after a lost answer", async () => {
  show();
  await row();
  await press("Criar texto para Portal");
  await sheet();
  server.use(
    http.put<{ channel: string }, Schemas["SavePropertyAdTextBody"]>(
      `${at}/:channel`,
      async ({ params, request }) => {
        const body = await request.json();
        sent.push({ channel: params.channel, body });
        saved = { ...saved, texts: [{ ...portal, text: body.text, version: 1 }] };
        return HttpResponse.error();
      },
      { once: true },
    ),
  );
  await press("Salvar");
  expect(await screen.findByRole("alert")).toBeInTheDocument();
  expect(field()).toHaveValue(start);
  await press("Salvar");
  expect(await screen.findByText("Texto salvo.")).toBeInTheDocument();
  const body = { version: 0, source_hash: "a".repeat(64), text: start };
  expect(sent).toEqual([{ channel: "portal", body }, { channel: "portal", body }]);
  expect(saved.texts).toMatchObject([{ text: start, version: 1 }]);
});

it("writes only from the property as it is now", async () => {
  const { client } = show();
  await row();
  const create = await screen.findByRole("button", { name: "Criar texto para Portal" });
  await waitFor(() => expect(create).toHaveAttribute("aria-disabled", "false"));
  property = { ...flat, version: flat.version + 1, sale_price_cents: 99_000_000 };
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  const read = `*/api/properties/${flat.id}`;
  server.use(
    http.get(read, async () => {
      await held;
      return refuse(500, "Falhou", null, "internal");
    }, { once: true }),
  );
  // Only the texts are read, and they say that the property is another one.
  saved = { ...saved, source_hash: "b".repeat(64) };
  await act(() => client.invalidateQueries({ queryKey: [...propertyKey(flat.id), "ad-texts"] }));
  await waitFor(() => expect(create).toHaveAttribute("aria-disabled", "true"));
  await userEvent.click(create);
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  release();
  expect(await screen.findByText(/^Não foi possível atualizar o imóvel\./)).toBeInTheDocument();
  await userEvent.click(create);
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

  await press("Tentar novamente");
  await waitFor(() => expect(create).toHaveAttribute("aria-disabled", "false"));
  await userEvent.click(create);
  await sheet();
  expect(field()).toHaveValue(textToSend(property, "Ana Corretora, CRECI-SP E-123"));
});

it("removes a text after asking, and not one that somebody else changed", async () => {
  saved.texts = [portal];
  const asks: (string | null)[] = [];
  server.use(
    http.delete(`${at}/portal`, ({ request }) => {
      const version = new URL(request.url).searchParams.get("version");
      asks.push(version);
      if (version !== String(saved.texts[0]?.version)) return refuse(409, "Mudou", null, "conflict");
      saved = { ...saved, texts: [] };
      return HttpResponse.json({ data: saved });
    }),
  );
  show();
  await row();
  await press("Apagar texto de Portal");
  expect(await screen.findByRole("alertdialog", { name: "Apagar o texto de Portal?" })).toBeInTheDocument();
  expect(asks).toEqual([]);
  saved = { ...saved, texts: [{ ...portal, text: "O da outra aba", version: 3 }] };
  await press("Apagar texto");
  expect(await screen.findByText(changeNotSaved)).toBeInTheDocument();
  expect(await screen.findByText("O da outra aba")).toBeInTheDocument();

  await press("Apagar texto de Portal");
  await press("Apagar texto");
  expect(await screen.findByText("Texto apagado.")).toBeInTheDocument();
  expect(asks).toEqual(["2", "3"]);
  expect(screen.queryByRole("button", { name: "Copiar texto do portal" })).not.toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { name: "Portal" })).toHaveFocus());
});

it("lets who only reads copy, and not write", async () => {
  saved.texts = [portal];
  show({ permissions: ["property:read"] });
  await row();
  expect(await screen.findByRole("button", { name: "Copiar texto do portal" })).toBeInTheDocument();
  // The profile was read too, and with it who could write would have the buttons.
  await act(() => delay(50));
  expect(screen.queryByRole("button", { name: /^(Editar|Criar|Apagar)/ })).not.toBeInTheDocument();
});

it("reads the texts again when the property changes", async () => {
  saved.texts = [portal];
  const { client } = show();
  await row();
  await screen.findByRole("button", { name: "Copiar texto do portal" });
  saved = { ...saved, texts: [{ ...portal, has_changed_property: true }] };
  await act(() => client.invalidateQueries({ queryKey: propertyKey(flat.id) }));
  expect(await screen.findByText("O imóvel mudou depois deste texto. Confira antes de copiar.")).toBeInTheDocument();
});
