import { File as NodeFile } from "node:buffer";
import { onlineManager } from "@tanstack/react-query";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import Link from "next/link";
import { Activity } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { loseNetworkIn } from "@/test/network-gone";
import { server } from "@/test/server";
import { broker, flat, refuse, renderSignedIn } from "../../shared/test-support";
import type { Photo, PhotosWaiting } from "../api/use-photos";
import { PhotosSection } from "./photos-section";

const push = vi.fn();
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }) }));

const at = `*/api/properties/${flat.id}/photos`;
let photos: Photo[];
let version: number;
let sent: { action: string | null; batch: string | null; place: string | null }[];
let signature: number;
let photosWaiting: PhotosWaiting | null;

const photo = (id: string, data: Partial<Photo> = {}): Photo => ({
  id,
  status: "ready",
  is_cover: false,
  caption: null,
  created_at: flat.created_at,
  versions: [{ width: 320, height: 240, url: `https://files.example.com/${id}` }],
  ...data,
});
const waiting = (id: string, status: Photo["status"]) => photo(id, { status, versions: [] });
const file = (name: string, type = "image/jpeg") => new NodeFile(["foto"], name, { type }) as unknown as File;

const album = () => {
  signature += 1;
  const cover = photos.find(({ status }) => status === "ready")?.id;
  const data = photos.map((one) => ({
    ...one,
    is_cover: one.id === cover,
    versions: one.versions.map((size) => ({ ...size, url: `${size.url}?signature=${signature}` })),
  }));
  return HttpResponse.json({ data, meta: { version, photos_waiting: photosWaiting } });
};

function open(permissions = broker) {
  return renderSignedIn(
    <>
      <PhotosSection id="fotos" title="Fotos" property={flat} />
      <Toaster />
    </>,
    permissions,
  );
}

const card = (position: number, count = photos.length) =>
  screen.findByRole("listitem", { name: `Foto ${position} de ${count}` });
const press = async (position: number, name: string) => {
  const inCard = within(await card(position));
  const more = inCard.getByRole("button", { name: `Mais ações da foto ${position}` });
  if (name !== "Tentar novamente" && more.getAttribute("aria-expanded") === "false") await userEvent.click(more);
  await userEvent.click(inCard.getByRole("button", { name: `${name} foto ${position}` }));
};
const add = (...files: File[]) => userEvent.upload(screen.getByLabelText("Fotos", { selector: "input" }), files, { applyAccept: false });
const queue = () => screen.queryByRole("list", { name: "Fotos em envio" });

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  photos = [photo("a"), photo("b", { caption: "Sala" }), photo("c")];
  version = 5;
  sent = [];
  signature = 0;
  photosWaiting = null;
  server.use(
    http.get(at, album),
    http.post(at, ({ request }) => {
      const { searchParams } = new URL(request.url);
      sent.push({
        action: searchParams.get("action_id"),
        batch: searchParams.get("batch_id"),
        place: searchParams.get("place"),
      });
      const added = waiting(`new-${sent.length}`, "preparing");
      photos = [...photos, added];
      return HttpResponse.json({ data: added }, { status: 201 });
    }),
  );
});

describe("photos of a property", () => {
  it.each<[PhotosWaiting, string]>([
    [{ count: 1, reason: "arriving" }, "Falta 1 foto deste imóvel. Ela chega sozinha."],
    [{ count: 3, reason: "arriving" }, "Faltam 3 fotos deste imóvel. Elas chegam sozinhas."],
    [{ count: 3, reason: "paused" }, "Faltam 3 fotos deste imóvel."],
    [{ count: 1, reason: "no_space" }, "Falta 1 foto deste imóvel. Libere espaço para recebê-la."],
    [{ count: 3, reason: "no_space" }, "Faltam 3 fotos deste imóvel. Libere espaço para recebê-las."],
    [{ count: 1, reason: "too_many" }, "Falta 1 foto deste imóvel, que já tem 40. Remova uma para recebê-la."],
    [{ count: 3, reason: "too_many" }, "Faltam 3 fotos deste imóvel, que já tem 40. Remova alguma para receber as que faltam."],
  ])("says to everybody why some have not arrived: %o", async (waits, text) => {
    photosWaiting = waits;
    open(["property:read"]);
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it("shows the photos in order, with the cover, and only reading to who cannot write", async () => {
    photos = [waiting("a", "failed"), waiting("b", "preparing"), photo("c", { caption: "Sala" })];
    open(["property:read"]);
    expect(within(await card(1)).getByText("Não foi possível preparar esta foto.")).toBeInTheDocument();
    expect(within(await card(2)).getByText("Preparando…")).toBeInTheDocument();
    const cover = await card(3);
    expect(within(cover).getByText("Capa")).toBeInTheDocument();
    expect(within(cover).getByRole("img", { name: "Sala" })).toHaveAttribute("src", expect.stringContaining("/c?"));
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.queryByText(/Evite fotos|envie um print/)).not.toBeInTheDocument();
  });

  it("keeps the question of a photo that fails behind it, with the focus in it", async () => {
    photos = [waiting("a", "preparing"), photo("b")];
    open();
    await press(1, "Remover");
    const question = screen.getByRole("alertdialog", { name: "Remover esta foto?" });
    photos = [waiting("a", "failed"), photo("b")];
    expect(await screen.findByText("Não foi possível preparar esta foto.", undefined, { timeout: 5_000 })).toBeInTheDocument();
    expect(question).toBeInTheDocument();
    expect(question).toContainElement(document.activeElement as HTMLElement);
    await userEvent.click(within(question).getByRole("button", { name: "Cancelar" }));
    const failed = within(await card(1));
    expect(failed.getByRole("button", { name: "Remover foto 1" })).toHaveFocus();
    await userEvent.click(failed.getByRole("button", { name: "Mais ações da foto 1" }));
    expect(failed.getAllByRole("button").map((button) => button.getAttribute("aria-label"))).toEqual([
      "Tentar novamente foto 1",
      "Mais ações da foto 1",
      "Remover foto 1",
    ]);
  }, 10_000);

  it("sends several in one batch, and one that fails does not lose the others", async () => {
    open();
    await card(1);
    expect(screen.getByRole("button", { name: "Adicionar fotos" })).toHaveAccessibleDescription(
      /Evite fotos com pessoas, placas de carro ou documentos\./,
    );
    server.use(
      http.post(
        at,
        ({ request }) => {
          sent.push({ action: new URL(request.url).searchParams.get("action_id"), batch: "", place: "1" });
          return refuse(500);
        },
        { once: true },
      ),
    );
    await add(file("1.jpg"), file("2.jpg"), file("3.heic", "image/heic"), file("4.pdf", "application/pdf"));
    await waitFor(() => expect(sent).toHaveLength(2));
    const rows = await waitFor(() => {
      const rows = within(queue()!).getAllByRole("listitem");
      expect(rows).toHaveLength(3);
      return rows;
    });
    expect(rows[1]).toHaveTextContent("Fotos HEIC ainda não são aceitas. Envie em JPG, ou tire um print da foto e envie o print.");
    expect(rows[2]).toHaveTextContent("Este arquivo não é JPG, PNG ou WebP.");
    expect(within(rows[2]).getByRole("alert")).toHaveTextContent("4.pdf: Este arquivo não é JPG, PNG ou WebP.");
    expect(within(rows[1]).queryByRole("button", { name: /Tentar novamente/ })).not.toBeInTheDocument();
    expect(sent[1].place).toBe("2");
    expect(await screen.findByText("Envio terminado. 2 fotos não foram enviadas. Confira se 1 foto foi enviada.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Tentar todas de novo" })).not.toBeInTheDocument();

    await userEvent.click(within(rows[0]).getByRole("button", { name: "Tentar novamente 1.jpg" }));
    await waitFor(() => expect(sent).toHaveLength(3));
    expect(sent[2]).toEqual({ action: sent[0].action, batch: sent[1].batch, place: "1" });
    expect(await card(5, 5)).toBeInTheDocument();
  });

  it.each([
    ["was saved", true],
    ["was not saved", false],
  ])("does not say that a photo failed when its answer was lost and it %s", async (_what, isSaved) => {
    photos = [photo("a")];
    open();
    await card(1);
    server.use(
      http.post(
        at,
        () => {
          if (isSaved) photos = [...photos, photo("b")];
          return HttpResponse.error();
        },
        { once: true },
      ),
    );
    await add(file("1.jpg"));
    const unsure = "Não deu para confirmar se a foto foi enviada. Verifique sua conexão e toque em Tentar novamente: ela não será enviada duas vezes.";
    expect(await screen.findByText(unsure)).toBeInTheDocument();
    expect(screen.getByText("Envio terminado. Confira se 1 foto foi enviada.")).toBeInTheDocument();
    expect(screen.queryByText(/não foi enviada/)).not.toBeInTheDocument();
    expect(await card(isSaved ? 2 : 1, isSaved ? 2 : 1)).toBeInTheDocument();
  });

  it("asks to check the photos when the lost one filled the last place: there is no button to try again", async () => {
    photos = Array.from({ length: 39 }, (_, index) => photo(`p${index}`));
    open();
    await card(1);
    server.use(
      http.post(at, () => {
        photos = [...photos, photo("last")];
        return HttpResponse.error();
      }),
    );
    await add(file("1.jpg"));
    const unsure = "Não deu para confirmar se a foto foi enviada. Verifique sua conexão e confira as fotos antes de repetir.";
    expect(await screen.findByText(unsure)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Tentar novamente 1.jpg" })).not.toBeInTheDocument();
  });

  it("keeps the doubt of every photo when trying again is refused before the API looks for them", async () => {
    photos = [photo("a")];
    open();
    await card(1);
    server.use(http.post(at, () => HttpResponse.error()));
    await add(file("1.jpg"), file("2.jpg"), file("3.jpg"));
    expect(await screen.findByText("Envio terminado. Confira se 3 fotos foram enviadas.")).toBeInTheDocument();

    let tries = 0;
    server.use(
      http.post(at, () => {
        tries += 1;
        return tries === 1 ? HttpResponse.json({ data: photo("b") }, { status: 201 }) : refuse(429, "x", null, "rate_limited");
      }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Tentar todas de novo" }));
    expect(await screen.findByText("Envio terminado. Confira se 2 fotos foram enviadas.")).toBeInTheDocument();
    expect(tries).toBe(2);
    expect(screen.queryByText(/não foi enviada|não foram enviadas/)).not.toBeInTheDocument();
    expect(screen.getAllByText(/^Não deu para confirmar se a foto foi enviada\. Muitas tentativas/)).toHaveLength(2);

    // The API looks for the photo before it says that there is no space: that one did not arrive.
    server.use(http.post(at, () => refuse(409, "Sem espaço.", null, "photo_space_full")));
    await userEvent.click(screen.getByRole("button", { name: "Tentar todas de novo" }));
    expect(await screen.findByText("Envio terminado. 2 fotos não foram enviadas.")).toBeInTheDocument();
  });

  it("stops the queue when there is no more space, with the reason", async () => {
    open();
    await card(1);
    let tries = 0;
    const full = "O espaço de fotos desta conta acabou.";
    server.use(
      http.post(at, () => {
        tries += 1;
        return refuse(409, full, null, "photo_space_full");
      }),
    );
    await add(file("1.jpg"), file("2.jpg"), file("3.jpg"));
    await waitFor(() => expect(screen.getAllByText(full)).toHaveLength(3));
    expect(tries).toBe(1);
  });

  it("cancels what is still going and keeps what arrived", async () => {
    photos = [photo("a")];
    open();
    await card(1);
    server.use(http.post(at, () => new Promise<never>(() => {})));
    await add(file("1.jpg"), file("2.jpg"));
    expect(await screen.findByText("Enviando. Faltam 2 fotos.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar envio" }));
    expect(await screen.findByText(/Envio cancelado/)).toBeInTheDocument();
    expect(queue()).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Adicionar fotos" })).toHaveFocus();
    expect(await card(1, 1)).toBeInTheDocument();
  });

  it("says that the sending stopped when the person left the page, and sends the rest again in order", async () => {
    const page = (mode: "visible" | "hidden") => (
      <Activity mode={mode}>
        <PhotosSection id="fotos" title="Fotos" property={flat} />
      </Activity>
    );
    const { rerender } = renderSignedIn(page("visible"), broker);
    await card(1);
    const first: (string | null)[] = [];
    server.use(
      http.post(
        at,
        ({ request }) => {
          first.push(new URL(request.url).searchParams.get("action_id"));
          photos = [...photos, waiting("arrived", "preparing")];
          return new Promise<never>(() => {});
        },
        { once: true },
      ),
    );
    await add(file("1.jpg"), file("2.jpg"), file("3.jpg"));
    await waitFor(() => expect(first).toHaveLength(1));
    rerender(page("hidden"));
    rerender(page("visible"));
    expect(await screen.findAllByText("O envio parou porque você saiu da página.")).toHaveLength(3);
    expect(screen.queryByText(/Faltam/)).not.toBeInTheDocument();
    expect(await card(4, 4)).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Tentar todas de novo" }));
    await waitFor(() => expect(sent.map(({ place }) => place)).toEqual(["1", "2", "3"]));
    expect(sent[0].action).toBe(first[0]);
    expect(await screen.findByText("Envio terminado.")).toBeInTheDocument();
  });

  it("sends only what fits in 40", async () => {
    photos = Array.from({ length: 39 }, (_, index) => photo(`p${index}`));
    open();
    await card(1);
    await add(file("1.jpg"), file("2.jpg"), file("3.jpg"));
    expect(await screen.findByText("Cabem 40 fotos por imóvel. 2 fotos não foram enviadas.")).toBeInTheDocument();
    expect(await screen.findByText(/Já são 40 fotos neste imóvel/)).toBeInTheDocument();
    expect(sent).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Adicionar fotos" })).toHaveAttribute("aria-disabled", "true");
  });

  it("moves a photo with the version on the screen, and says when the order changed elsewhere", async () => {
    const orders: unknown[] = [];
    server.use(
      http.put(`${at}/order`, async ({ request }) => {
        const body = (await request.json()) as { version: number; photo_ids: string[] };
        orders.push(body);
        if (body.version !== version) return refuse(409, "Conflito", null, "conflict");
        photos = body.photo_ids.map((id) => photos.find((one) => one.id === id)!);
        version += 1;
        return album();
      }),
    );
    open();
    await press(3, "Tornar capa");
    await waitFor(async () => expect(within(await card(1)).getByRole("img")).toHaveAttribute("src", expect.stringContaining("/c?")));
    expect(orders).toEqual([{ version: 5, photo_ids: ["c", "a", "b"] }]);
    expect(screen.getByText("Foto movida para a posição 1 de 3.")).toBeInTheDocument();
    await waitFor(async () => expect(await card(1)).toHaveFocus());
    await press(1, "Depois");
    await waitFor(() => expect(screen.getByRole("button", { name: "Depois foto 2" })).toHaveFocus());

    version = 9;
    await press(1, "Antes");
    expect(orders).toHaveLength(2);
    await press(1, "Depois");
    expect(await screen.findByText(/As fotos deste imóvel mudaram em outro lugar/)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Depois foto 1" })).toHaveFocus());

    version = 12;
    photos = photos.slice(1);
    await userEvent.click(screen.getByRole("button", { name: "Depois foto 1" }));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Fotos" })).toHaveFocus());
  });

  it("keeps only one button in each photo until the person asks to change it, and nothing of a problem hidden", async () => {
    photos = [photo("a"), waiting("b", "failed"), photo("c")];
    open();
    const names = async (position: number) =>
      within(await card(position)).getAllByRole("button").map((button) => button.getAttribute("aria-label"));
    expect(await names(1)).toEqual(["Mais ações da foto 1"]);
    expect(await names(2)).toEqual(["Tentar novamente foto 2", "Mais ações da foto 2", "Remover foto 2"]);
    const more = within(await card(3)).getByRole("button", { name: "Mais ações da foto 3" });
    more.focus();
    await userEvent.keyboard("{Enter}");
    expect(more).toHaveFocus();
    expect(await names(3)).toEqual(
      ["Mais ações da", "Tornar capa", "Antes", "Depois", "Legenda da", "Remover"].map((name) => `${name} foto 3`),
    );
    expect(await names(1)).toEqual(["Mais ações da foto 1"]);
    await userEvent.click(within(await card(1)).getByRole("button", { name: "Mais ações da foto 1" }));
    // The first one is the cover already.
    expect(await names(1)).not.toContain("Tornar capa foto 1");
    await userEvent.click(more);
    expect(await names(3)).toEqual(["Mais ações da foto 3"]);
  });

  it("asks before leaving while it sends, also when closing the tab", async () => {
    renderSignedIn(
      <>
        <Link href="/imoveis">Imóveis</Link>
        <PhotosSection id="fotos" title="Fotos" property={flat} />
      </>,
      broker,
    );
    await card(1);
    const closes = () => window.dispatchEvent(new Event("beforeunload", { cancelable: true }));
    expect(closes()).toBe(true);
    server.use(http.post(at, () => new Promise<never>(() => {})));
    await add(file("1.jpg"));
    await screen.findByText("Enviando. Falta 1 foto.");
    expect(closes()).toBe(false);
    await userEvent.click(screen.getByRole("link", { name: "Imóveis" }));
    const question = await screen.findByRole("alertdialog", { name: "Parar o envio das fotos?" });
    await userEvent.click(within(question).getByRole("button", { name: "Continuar enviando" }));
    expect(push).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("link", { name: "Imóveis" }));
    await userEvent.click(await screen.findByRole("button", { name: "Sair" }));
    expect(push).toHaveBeenCalledWith("/imoveis");
  });

  it("asks for new addresses when the oldest one is about to end", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      photos = [photo("a"), waiting("b", "failed")];
      server.use(
        http.post(`${at}/b/preparation`, () => {
          photos = [photo("a"), photo("b")];
          return HttpResponse.json({ data: photos[1] });
        }),
      );
      open();
      const address = async () => within(await card(1)).getByRole("img").getAttribute("src");
      const first = await address();
      await vi.advanceTimersByTimeAsync(6 * 60_000);
      fireEvent.click(screen.getByRole("button", { name: "Tentar novamente foto 2" }));
      await waitFor(async () => expect(within(await card(2)).getByRole("img")).toBeInTheDocument());
      expect(await address()).toBe(first);
      await vi.advanceTimersByTimeAsync(3 * 60_000);
      await waitFor(async () => expect(await address()).not.toBe(first));
    } finally {
      vi.useRealTimers();
    }
  });

  it("says what to do with a photo that is too large, or that could not be prepared", async () => {
    photos = [photo("a"), waiting("b", "failed")];
    open();
    expect(within(await card(2)).getByText("Se tentar de novo não resolver, remova e envie um print dela.")).toBeInTheDocument();
    await add(Object.defineProperty(file("grande.jpg"), "size", { value: 20 * 1024 * 1024 + 1 }));
    expect(await screen.findByText("A foto passa de 20 MB. Envie uma versão menor ou um print dela.")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("keeps the address of a photo on the screen when the list comes again", async () => {
    photos = [photo("a"), waiting("b", "failed")];
    server.use(
      http.post(`${at}/b/preparation`, () => {
        photos = [photo("a"), photo("b")];
        return HttpResponse.json({ data: photos[1] });
      }),
    );
    open();
    const before = within(await card(1)).getByRole("img").getAttribute("src");
    await press(2, "Tentar novamente");
    await waitFor(async () => expect(within(await card(2)).getByRole("img")).toBeInTheDocument());
    expect(within(await card(1)).getByRole("img")).toHaveAttribute("src", before);
  });

  it("saves the caption, up to 120 characters", async () => {
    const saved: unknown[] = [];
    server.use(
      http.patch(`${at}/a`, async ({ request }) => {
        const body = (await request.json()) as { caption: string };
        saved.push(body);
        photos = [photo("a", body), ...photos.slice(1)];
        return HttpResponse.json({ data: photos[0] });
      }),
    );
    open();
    await press(1, "Legenda da");
    const dialog = await screen.findByRole("dialog", { name: "Legenda da foto 1" });
    const field = within(dialog).getByRole("textbox", { name: "Legenda" });
    expect(field).toHaveAccessibleDescription("Não escreva nome, telefone nem o número do imóvel.");
    await userEvent.click(field);
    await userEvent.paste("a".repeat(121));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText("Use no máximo 120 caracteres.")).toBeInTheDocument();
    await userEvent.clear(field);
    await userEvent.type(field, " Varanda ");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await screen.findByRole("img", { name: "Varanda" })).toBeInTheDocument();
    expect(saved).toEqual([{ caption: "Varanda" }]);
  });

  it("comes back with the caption that was typed after the 5 minutes of the cache", async () => {
    const page = (mode: "visible" | "hidden") => (
      <Activity mode={mode}>
        <PhotosSection id="fotos" title="Fotos" property={flat} />
      </Activity>
    );
    const { client, rerender } = renderSignedIn(page("visible"), broker);
    await press(1, "Legenda da");
    await userEvent.type(await screen.findByRole("textbox", { name: "Legenda" }), "Varanda");
    rerender(page("hidden"));
    client.removeQueries({
      type: "inactive",
      predicate: ({ gcTime, queryKey }) => queryKey.includes(flat.id) && (gcTime ?? 0) <= 5 * 60_000,
    });
    rerender(page("visible"));
    expect(await screen.findByRole("textbox", { name: "Legenda" })).toHaveValue("Varanda");
  });

  it("asks nothing of an address that expired while the photos were kept, until they are read again", async () => {
    photos = [photo("a")];
    const { client, rerender } = renderSignedIn(<PhotosSection id="fotos" title="Fotos" property={flat} />, broker);
    const image = async () => within(await card(1)).queryByRole("img")?.getAttribute("src") ?? null;
    expect(await image()).toContain("signature=1");
    rerender(<p>Outra página</p>);
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.get(at, async () => {
        await held;
        return album();
      }),
    );
    vi.setSystemTime(Date.now() + 20 * 60_000);
    onTestFinished(() => void vi.useRealTimers());
    rerender(<PhotosSection id="fotos" title="Fotos" property={flat} />);
    expect(await image()).toBeNull();
    answer();
    await waitFor(async () => expect(await image()).toContain("signature=2"));
    expect(client.isFetching()).toBe(0);
  });

  it("closes the caption, and says that the text is gone, when the photos left the cache with the page hidden", async () => {
    const page = (mode: "visible" | "hidden") => (
      <>
        <Activity mode={mode}>
          <PhotosSection id="fotos" title="Fotos" property={flat} />
        </Activity>
        <Toaster />
      </>
    );
    const { client, rerender } = renderSignedIn(page("visible"), broker);
    await press(1, "Legenda da");
    await userEvent.type(await screen.findByRole("textbox", { name: "Legenda" }), "Varanda");
    rerender(page("hidden"));
    // As the cache does by itself after 5 minutes.
    client.removeQueries({ type: "inactive", predicate: ({ queryKey }) => queryKey.includes(flat.id) });
    rerender(page("visible"));
    expect(await screen.findByText("O que você digitou não foi salvo.")).toBeInTheDocument();
    expect(await card(1)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("says what became of a removal without waiting for the network to come back", async () => {
    server.use(http.delete(`${at}/a`, () => HttpResponse.error()));
    const { client } = open();
    await press(1, "Remover");
    const back = loseNetworkIn(client, at);
    photos = photos.slice(1);
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover foto" }));
    expect(await screen.findByText("Não deu para confirmar se a foto foi removida. Verifique sua conexão e confira as fotos antes de repetir.")).toBeInTheDocument();
    expect(onlineManager.isOnline()).toBe(false);
    back();
    expect(await card(1, 2)).toBeInTheDocument();
  });

  it("says that the order or the preparation may have changed, until another try has its answer", async () => {
    photos = [photo("a"), waiting("b", "failed")];
    let isLost = true;
    server.use(
      http.post(`${at}/b/preparation`, () => (isLost ? refuse(500) : HttpResponse.json({ data: photos[1] }))),
      http.put(`${at}/order`, () => refuse(500)),
    );
    open();
    await press(1, "Depois");
    expect(await screen.findByText("Não deu para confirmar se a ordem das fotos mudou. Confira a ordem antes de repetir.")).toBeInTheDocument();
    await press(2, "Tentar novamente");
    const doubt = "Não deu para confirmar se a foto está sendo preparada. Se Tentar novamente ainda aparecer, toque nele.";
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    isLost = false;
    await waitFor(async () => expect(within(await card(2)).getByRole("button", { name: /^Tentar novamente/ })).toHaveAttribute("aria-disabled", "false"));
    await press(2, "Tentar novamente");
    await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
  });

  it("says of a refused removal that the photos changed when only the preparation had no answer", async () => {
    photos = [photo("a"), waiting("b", "failed")];
    server.use(
      http.post(`${at}/b/preparation`, () => refuse(500)),
      http.delete(`${at}/b`, () => refuse(409, "Conflito", null, "conflict")),
    );
    open();
    await press(2, "Tentar novamente");
    const doubt = /^Não deu para confirmar se a foto está sendo preparada\./;
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    await press(2, "Remover");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover foto" }));
    await waitFor(() => expect(document.querySelectorAll("[data-sonner-toast]")).toHaveLength(2));
    expect(screen.queryByText(/^Não deu para confirmar se a foto foi removida/)).not.toBeInTheDocument();
    expect(screen.getByText(doubt)).toBeInTheDocument();
  });

  it("goes on to the next photo without waiting for the network to come back", async () => {
    const { client } = open();
    await card(1);
    loseNetworkIn(client, at);
    await add(file("um.jpg"), file("dois.jpg"));
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(onlineManager.isOnline()).toBe(false);
  });

  it("removes a photo only after asking, and goes to the next one", async () => {
    server.use(
      http.delete(`${at}/a`, () => {
        photos = photos.slice(1);
        return new HttpResponse(null, { status: 204 });
      }),
    );
    open();
    await press(1, "Remover");
    const question = await screen.findByRole("alertdialog", { name: "Remover esta foto?" });
    expect(question).toHaveTextContent("Não é possível restaurar.");
    await userEvent.click(within(question).getByRole("button", { name: "Remover foto" }));
    expect(await screen.findByText("Foto removida.")).toBeInTheDocument();
    await waitFor(async () => expect(await card(1, 2)).toHaveFocus());
  });
});
