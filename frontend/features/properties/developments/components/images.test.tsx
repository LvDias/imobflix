import { File as NodeFile } from "node:buffer";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { server } from "@/test/server";
import type { Photo } from "../../record/api/use-photos";
import { broker, list, renderSignedIn } from "../../shared/test-support";
import type { Development } from "../api/use-developments";
import { inventado, twoBedrooms } from "../test-support";
import { DevelopmentPage } from "./development-page";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), back: vi.fn(), push: vi.fn() }) }));

const at = `*/api/developments/${inventado.id}`;
const ofPlan = `${at}/floor-plans/${twoBedrooms.id}/photos`;
const image = (id: string, data: Partial<Photo> = {}): Photo => ({
  id,
  status: "ready",
  is_cover: false,
  caption: null,
  created_at: "2026-12-20T15:00:00Z",
  versions: [320, 1280].map((width) => ({ width, height: width, url: `https://files.example.com/${id}-${width}` })),
  ...data,
});
const file = (name: string) => new NodeFile(["imagem"], name, { type: "image/png" }) as unknown as File;
const answer = (images: Photo[]) => HttpResponse.json({ data: images, meta: { version: 4 } });

let saved: Development;
let images: Photo[];
let planImages: Photo[];

function open(development: Partial<Development> = {}, permissions = broker) {
  saved = { ...inventado, floor_plans: [{ ...twoBedrooms, photos_count: planImages.length }], ...development };
  return renderSignedIn(
    <>
      <DevelopmentPage id={inventado.id} />
      <Toaster />
    </>,
    permissions,
    true,
    true,
  );
}
async function section() {
  await userEvent.click(await screen.findByRole("button", { name: "Abrir tudo" }));
  return screen.findByRole("region", { name: "Imagens" });
}
async function openPlan() {
  await screen.findByRole("heading", { level: 3, name: twoBedrooms.name });
  // Who only reads has the images in sight.
  const more = screen.queryByRole("button", { name: `Mais ações ${twoBedrooms.name}` });
  if (more) await userEvent.click(more);
  await userEvent.click(await screen.findByRole("button", { name: `Imagens (${planImages.length}) ${twoBedrooms.name}` }));
  return screen.findByRole("dialog", { name: `Imagens da planta ${twoBedrooms.name}` });
}
const choose = (area: HTMLElement, ...files: File[]) =>
  userEvent.upload(within(area).getByLabelText("Imagens", { selector: "input" }), files, { applyAccept: false });

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  images = [image("a", { caption: "Fachada" }), image("b")];
  planImages = [image("p"), image("q")];
  server.use(
    http.get("*/api/developments/places", () => HttpResponse.json({ data: [] })),
    http.get("*/api/developers", () => list([])),
    http.get(at, () => HttpResponse.json({ data: saved })),
    http.get(`${at}/history`, () => list([])),
    http.get(`${at}/photos`, () => answer(images)),
    http.get(ofPlan, () => answer(planImages)),
  );
});

it("shows the images of the development, and moves, describes and removes them", async () => {
  const sent: unknown[] = [];
  server.use(
    http.put(`${at}/photos/order`, async ({ request }) => {
      sent.push(await request.json());
      images = [...images].reverse();
      return answer(images);
    }),
    http.delete(`${at}/photos/a`, () => {
      images = images.filter(({ id }) => id !== "a");
      return new HttpResponse(null, { status: 204 });
    }),
  );
  open();
  const area = await section();
  expect(await within(area).findByRole("img", { name: "Fachada" })).toBeInTheDocument();
  expect(within(area).getByRole("img", { name: "Imagem 2 de Residencial Inventado" })).toBeInTheDocument();
  expect(within(area).getByRole("button", { name: "Adicionar imagens" })).toHaveAccessibleDescription(
    /Até 40 imagens\. A primeira é a capa\. Diga na legenda quando for perspectiva ou imagem ilustrativa\./,
  );
  expect(within(area).queryByRole("link")).not.toBeInTheDocument();

  await userEvent.click(within(area).getByRole("button", { name: "Mais ações da imagem 1" }));
  await userEvent.click(within(area).getByRole("button", { name: "Depois imagem 1" }));
  expect(await within(area).findByText("Imagem movida para a posição 2 de 2.")).toBeInTheDocument();
  expect(sent).toEqual([{ version: 4, photo_ids: ["b", "a"] }]);

  await userEvent.click(within(area).getByRole("button", { name: "Remover imagem 2" }));
  const question = await screen.findByRole("alertdialog", { name: "Remover esta imagem?" });
  await userEvent.click(within(question).getByRole("button", { name: "Remover imagem" }));
  expect(await screen.findByText("Imagem removida.")).toBeInTheDocument();
  await waitFor(() => expect(within(area).getAllByRole("img")).toHaveLength(1));
});

it("goes from what is missing to the button that adds the images", async () => {
  images = [];
  open({ missing: ["photos"] });
  const area = await screen.findByRole("region", { name: "Imagens" });
  expect(await within(area).findByText("Nenhuma imagem.")).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: /Falta 1 dado/ }));
  const missing = screen.getByRole("region", { name: "Falta preencher" });
  await userEvent.click(within(missing).getByRole("button", { name: "Imagens" }));
  expect(within(area).getByRole("button", { name: "Adicionar imagens" })).toHaveFocus();
});

it("sends an image of a floor plan, and reads the floor plan again", async () => {
  const sent: string[] = [];
  server.use(
    http.post(ofPlan, ({ request }) => {
      sent.push(new URL(request.url).searchParams.get("place") ?? "");
      planImages = [...planImages, image("r")];
      saved = { ...saved, floor_plans: [{ ...twoBedrooms, photos_count: planImages.length }] };
      return HttpResponse.json({ data: image("r") }, { status: 201 });
    }),
  );
  planImages = [1, 2, 3, 4].map((n) => image(`p${n}`));
  open();
  const sheet = await openPlan();
  const link = await within(sheet).findByRole("link", {
    name: /^Planta 2 quartos com suíte, imagem 1.*abre em outra aba/,
  });
  expect(link).toHaveAttribute("href", "https://files.example.com/p1-1280");
  expect(link).toHaveAttribute("target", "_blank");
  await choose(sheet, file("1.png"), file("2.png"));
  expect(await within(sheet).findByText("Cabem 5 imagens por planta. 1 imagem não foi enviada.")).toBeInTheDocument();
  expect(await within(sheet).findByText(/Já são 5 imagens nesta planta/)).toBeInTheDocument();
  expect(sent).toEqual(["1"]);
  await userEvent.keyboard("{Escape}");
  await waitFor(() =>
    expect(screen.getByRole("button", { name: `Imagens (5) ${twoBedrooms.name}` })).toHaveFocus(),
  );
});

it("asks before closing the sheet while an image is being sent", async () => {
  server.use(http.post(ofPlan, () => new Promise<never>(() => {})));
  open();
  const sheet = await openPlan();
  await within(sheet).findAllByRole("img");
  await choose(sheet, file("1.png"));
  await within(sheet).findByText("Enviando. Falta 1 imagem.");
  await userEvent.keyboard("{Escape}");
  const question = await screen.findByRole("alertdialog", { name: "Parar o envio das imagens?" });
  await userEvent.click(within(question).getByRole("button", { name: "Continuar enviando" }));
  expect(within(sheet).getByText("Enviando. Falta 1 imagem.")).toBeInTheDocument();
  await userEvent.keyboard("{Escape}");
  await userEvent.click(await screen.findByRole("button", { name: "Sair" }));
  await waitFor(() => expect(sheet).not.toBeInTheDocument());
});

it("offers the images of a floor plan to who only reads when there are some", async () => {
  open({}, ["property:read"]);
  const sheet = await openPlan();
  expect(await within(sheet).findAllByRole("img")).toHaveLength(2);
  expect(within(sheet).queryByRole("button", { name: "Adicionar imagens" })).not.toBeInTheDocument();
});

it("keeps the focus in the sheet when an image leaves: on the next one, and then on the title", async () => {
  server.use(
    http.delete(`${ofPlan}/:photo`, ({ params }) => {
      planImages = planImages.filter(({ id }) => id !== params.photo);
      return new HttpResponse(null, { status: 204 });
    }),
  );
  open();
  const sheet = await openPlan();
  const removeFirst = async () => {
    await userEvent.click(await within(sheet).findByRole("button", { name: "Mais ações da imagem 1" }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Remover imagem 1" }));
    const question = await screen.findByRole("alertdialog", { name: "Remover esta imagem?" });
    await userEvent.click(within(question).getByRole("button", { name: "Remover imagem" }));
  };
  await removeFirst();
  await waitFor(() => expect(within(sheet).getByRole("listitem", { name: "Imagem 1 de 1" })).toHaveFocus());
  await removeFirst();
  expect(await within(sheet).findByText("Nenhuma imagem.")).toBeInTheDocument();
  await waitFor(() => expect(within(sheet).getByRole("heading", { level: 2 })).toHaveFocus());
});

function holdSending() {
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  server.use(
    http.post(ofPlan, async () => {
      await held;
      planImages = [...planImages, image("r")];
      return HttpResponse.json({ data: image("r") }, { status: 201 });
    }),
  );
  return () => release();
}

it("takes the question away when the sending ends behind it", async () => {
  const release = holdSending();
  open();
  const sheet = await openPlan();
  await within(sheet).findAllByRole("img");
  await choose(sheet, file("1.png"));
  await within(sheet).findByText("Enviando. Falta 1 imagem.");
  await userEvent.keyboard("{Escape}");
  const question = await screen.findByRole("alertdialog", { name: "Parar o envio das imagens?" });
  release();
  await waitFor(() => expect(question).not.toBeInTheDocument());
  expect(sheet).toBeInTheDocument();
  await waitFor(() => expect(within(sheet).getAllByRole("img")).toHaveLength(3));
});

it("keeps the sheet while it sends when somebody else removes the floor plan", async () => {
  const release = holdSending();
  const { client } = open();
  const sheet = await openPlan();
  await within(sheet).findAllByRole("img");
  await choose(sheet, file("1.png"));
  await within(sheet).findByText("Enviando. Falta 1 imagem.");
  saved = { ...saved, floor_plans: [] };
  await client.invalidateQueries();
  expect(await screen.findByText("Nenhuma planta ainda.")).toBeInTheDocument();
  expect(within(sheet).getByText("Enviando. Falta 1 imagem.")).toBeInTheDocument();
  release();
  await waitFor(() => expect(within(sheet).queryByText("Enviando. Falta 1 imagem.")).not.toBeInTheDocument());
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Plantas e preços" })).toHaveFocus());
});
