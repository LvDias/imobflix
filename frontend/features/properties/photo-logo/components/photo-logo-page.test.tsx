import { File as NodeFile } from "node:buffer";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { beforeEach, expect, it, vi } from "vitest";
import { heldRequest } from "@/test/late-failure";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { server } from "@/test/server";
import { broker, refuse, renderSignedIn } from "../../shared/test-support";
import type { PhotoLogo } from "../api/use-photo-logo";
import { PhotoLogoPage, PhotoLogoSettingsRow } from "./photo-logo-page";

const at = "*/api/photo-logo";
let logo: PhotoLogo;
let reads: number;
let sent: string[];

const answered = () => HttpResponse.json({ data: { ...logo, logo_url: logo.logo_url && `${logo.logo_url}?signature=${reads}` } });
const saved = (version: number) => `https://files.example.com/logo-${version}`;
const file = (name = "logo.png", type = "image/png") => new NodeFile(["logo"], name, { type }) as unknown as File;
const choose = async (one: File) => userEvent.upload(await screen.findByLabelText("Arquivo da logo"), one, { applyAccept: false });
const button = (name: string) => screen.getByRole("button", { name });
const press = (name: string) => userEvent.click(button(name));
const example = (which: string) => screen.queryByRole("img", { name: `Foto de exemplo com a logo ${which} no canto de baixo, à direita` });

beforeEach(() => {
  logo = { logo_url: saved(3), version: 3, can_change: true, photos_total: 80, photos_waiting: 0, photos_failed: 0 };
  reads = 0;
  sent = [];
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:chosen"), revokeObjectURL: vi.fn() }));
  server.use(
    http.get(at, () => {
      reads += 1;
      return answered();
    }),
    http.put(at, async ({ request }) => {
      sent.push(`PUT ${new URL(request.url).search} ${await request.text()}`);
      logo = { ...logo, version: logo.version + 1, logo_url: saved(logo.version + 1), photos_waiting: 80 };
      return answered();
    }),
    http.delete(at, ({ request }) => {
      sent.push(`DELETE ${new URL(request.url).search}`);
      logo = { ...logo, version: logo.version + 1, logo_url: null, photos_waiting: 1 };
      return answered();
    }),
  );
});

it("shows the chosen logo on the example first, and only sends it with Salvar", async () => {
  logo = { ...logo, logo_url: null };
  renderSignedIn(<PhotoLogoPage />);
  expect(await screen.findByText("Nenhuma logo ainda.")).toBeInTheDocument();
  expect(button("Escolher logo")).toHaveAccessibleDescription(/até 5 MB\. Prefira um PNG com fundo transparente e pelo menos 500 pixels de largura\./);
  expect(screen.queryByRole("button", { name: "Remover logo" })).not.toBeInTheDocument();
  await choose(file());
  expect(example("escolhida")?.querySelector("img")).toHaveAttribute("src", "blob:chosen");
  expect(sent).toEqual([]);

  await press("Salvar");
  expect(await screen.findByText("Logo salva.")).toBeInTheDocument();
  expect(sent).toEqual(["PUT ?version=3 logo"]);
  expect(screen.getByRole("img", { name: "Logo atual da conta" })).toHaveAttribute("src", expect.stringContaining("/logo-4?"));
  expect(example("atual")).toBeInTheDocument();
  expect(screen.getByText("Atualizando as fotos: faltam 80 de 80.")).toBeInTheDocument();
  expect(button("Trocar logo")).toHaveFocus();
  expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:chosen");
});

it("shows a small logo as small as it is in the photos", async () => {
  renderSignedIn(<PhotoLogoPage />);
  await screen.findByRole("button", { name: "Trocar logo" });
  const image = example("atual")!.querySelector("img")!;
  Object.defineProperties(image, { naturalWidth: { value: 192 }, naturalHeight: { value: 144 } });
  fireEvent.load(image);
  expect(image).toHaveStyle({ maxWidth: "10%", maxHeight: "10%" });
  // The size stays with this one: another logo is another image.
  await choose(file());
  expect(example("escolhida")!.querySelector("img")).not.toBe(image);
});

it.each([
  [1, "1 foto não pôde ser atualizada e continua como estava."],
  [3, "3 fotos não puderam ser atualizadas e continuam como estavam."],
])("says that %i of the photos stayed as they were", async (photos_failed, text) => {
  logo = { ...logo, photos_failed };
  renderSignedIn(<PhotoLogoPage />);
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(screen.queryByText(/^Atualizando as fotos/)).not.toBeInTheDocument();
});

it("gives up the chosen logo with Cancelar", async () => {
  renderSignedIn(<PhotoLogoPage />);
  await choose(file());
  await press("Cancelar");
  expect(example("atual")).toBeInTheDocument();
  expect(button("Trocar logo")).toHaveFocus();
  expect(sent).toEqual([]);
});

it("asks before removing the logo", async () => {
  renderSignedIn(<PhotoLogoPage />);
  await userEvent.click(await screen.findByRole("button", { name: "Remover logo" }));
  const question = screen.getByRole("alertdialog", { name: "Remover a logo?" });
  expect(sent).toEqual([]);
  await userEvent.click(within(question).getByRole("button", { name: "Remover logo" }));
  expect(await screen.findByText("Logo removida.")).toBeInTheDocument();
  expect(sent).toEqual(["DELETE ?version=3"]);
  expect(screen.getByText("Nenhuma logo ainda.")).toBeInTheDocument();
  expect(screen.getByText("Atualizando as fotos: falta 1 de 80.")).toBeInTheDocument();
  await waitFor(() => expect(button("Escolher logo")).toHaveFocus());
});

it.each([
  [file("logo.heic", "image/heic"), /^Logos HEIC ainda não são aceitas\./],
  [file("logo.svg", "image/svg+xml"), "Este arquivo não é uma imagem JPG, PNG ou WebP."],
  [Object.defineProperty(file(), "size", { value: 5 * 1024 * 1024 + 1 }), "A logo passa de 5 MB. Envie uma versão menor."],
])("refuses a file that the API would refuse, without sending it", async (refused, text) => {
  renderSignedIn(<PhotoLogoPage />);
  await choose(refused);
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
});

it.each([
  ["a file that is not an image", () => refuse(422, "Não foi possível ler esta imagem.", "logo", "validation_error"), "Não foi possível ler esta imagem."],
  [
    "an answer that was lost",
    () => HttpResponse.error(),
    "Não deu para confirmar se a logo foi salva. Verifique sua conexão e confira a logo atual antes de salvar de novo.",
  ],
])("keeps the chosen logo after %s", async (_what, answer, text) => {
  server.use(http.put(at, answer));
  renderSignedIn(<PhotoLogoPage />);
  await choose(file());
  await press("Salvar");
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(example("escolhida")).toBeInTheDocument();
  expect(button("Salvar")).toHaveAttribute("aria-disabled", "false");
});

it("after a change made elsewhere, shows the new logo and saves over it only when asked again", async () => {
  server.use(http.put(at, () => refuse(409, "Mudou", null, "conflict"), { once: true }));
  renderSignedIn(<PhotoLogoPage />);
  await choose(file());
  logo = { ...logo, version: 7, logo_url: saved(7) };
  await press("Salvar");
  expect(await screen.findByText("A logo que você escolheu continua aqui.")).toBeInTheDocument();
  await press("Recarregar");
  await waitFor(() =>
    expect(screen.getByRole("img", { name: "Logo atual da conta" })).toHaveAttribute("src", expect.stringContaining("/logo-7?")),
  );
  await press("Salvar");
  expect(await screen.findByText("Logo salva.")).toBeInTheDocument();
  expect(sent).toEqual(["PUT ?version=7 logo"]);
});

it("takes the buttons away from who lost the permission, and says why nothing was saved", async () => {
  server.use(
    http.put(at, () => {
      logo = { ...logo, can_change: false };
      return refuse(403, "Sem permissão", null, "forbidden");
    }),
  );
  renderSignedIn(<PhotoLogoPage />);
  await choose(file());
  await press("Salvar");
  expect(await screen.findByText("Você não tem permissão para fazer isso.")).toBeInTheDocument();
  expect(await screen.findByText("Só o titular e os administradores mudam a logo.")).toBeInTheDocument();
  expect(example("atual")).toBeInTheDocument();
});

it("only shows the logo and the example to who cannot change it", async () => {
  logo = { ...logo, can_change: false };
  renderSignedIn(<PhotoLogoPage />, ["property:read"]);
  expect(await screen.findByText("Só o titular e os administradores mudam a logo.")).toBeInTheDocument();
  expect(screen.getByRole("img", { name: "Logo atual da conta" })).toBeInTheDocument();
  expect(example("atual")).toBeInTheDocument();
  expect(screen.queryByRole("button")).not.toBeInTheDocument();
});

it("reads again every 30 seconds only while photos are missing, and does not download the same logo again", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  try {
    logo = { ...logo, photos_waiting: 12 };
    renderSignedIn(<PhotoLogoPage />);
    expect(await screen.findByText("Atualizando as fotos: faltam 12 de 80.")).toBeInTheDocument();
    logo = { ...logo, photos_waiting: 0 };
    await act(() => vi.advanceTimersByTimeAsync(30_000));
    await waitFor(() => expect(screen.queryByText(/^Atualizando as fotos/)).not.toBeInTheDocument());
    expect(reads).toBe(2);
    expect(screen.getByRole("img", { name: "Logo atual da conta" })).toHaveAttribute("src", `${saved(3)}?signature=1`);
    await act(() => vi.advanceTimersByTimeAsync(90_000));
    expect(reads).toBe(2);
  } finally {
    vi.useRealTimers();
  }
});

it("offers to try again when it does not load", async () => {
  server.use(http.get(at, () => refuse(500), { once: true }));
  renderSignedIn(<PhotoLogoPage />);
  await userEvent.click(await screen.findByRole("button", { name: "Tentar novamente" }));
  expect(await screen.findByRole("img", { name: "Logo atual da conta" })).toBeInTheDocument();
});

it("tells in a notice a failure that arrives after the person left the page", async () => {
  const notice = vi.spyOn(toast, "error");
  const { held, release, fail } = heldRequest();
  const isSent = vi.fn();
  server.use(
    http.put(at, () => {
      isSent();
      return fail();
    }),
  );
  renderSignedIn(<PageLeftBehind><PhotoLogoPage /></PageLeftBehind>);
  await choose(file());
  await press("Salvar");
  await waitFor(() => expect(isSent).toHaveBeenCalled());
  await hidePage(true);
  release();
  await held;
  await waitFor(() =>
    expect(notice).toHaveBeenCalledExactlyOnceWith(
      "O envio de “Logo nas fotos” pode ter sido salvo. Confira antes de repetir.",
      expect.objectContaining({ duration: Infinity }),
    ),
  );
  notice.mockRestore();
});

it.each([
  ["who sees the properties", broker, true, 1],
  ["who does not see them", ["finance:access"], true, 0],
  ["an account without them", broker, false, 0],
])("has its row in Configurações for %s", (_who, permissions, properties_enabled, rows) => {
  renderSignedIn(<PhotoLogoSettingsRow />, permissions, properties_enabled);
  expect(screen.queryAllByRole("link", { name: /^Logo nas fotos/ })).toHaveLength(rows);
});
