import { useState } from "react";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { labelColors, type CustomerLabel, type LabelColor } from "./label-badge";
import { LabelPicker } from "./label-picker";
import { MemberPicker } from "./member-picker";
import { member, renderSignedIn, serveMembers } from "./test-support";

const colors = Object.keys(labelColors) as LabelColor[];
const labels: CustomerLabel[] = colors.map((color) => ({ id: color, color, name: `Ação ${labelColors[color].name}` }));

function Labels({ data, failed = false, refetch = vi.fn() }: { data?: CustomerLabel[]; failed?: boolean; refetch?: () => Promise<never> }) {
  const [value, setValue] = useState(["red"]);
  return (
    <>
      <LabelPicker query={{ data, isFetching: false, isLoadingError: failed, refetch }} value={value} onChange={setValue} />
      <output>{value.join()}</output>
    </>
  );
}

describe("LabelPicker", () => {
  it("searches from 8 labels on, ignoring case and accents, and keeps what is hidden", async () => {
    renderSignedIn(<Labels data={labels} />);
    await userEvent.type(screen.getByRole("searchbox", { name: "Buscar etiqueta" }), "acao AZUL");
    expect(screen.getAllByRole("checkbox")).toHaveLength(1);
    await userEvent.click(screen.getByRole("checkbox", { name: "Ação Azul" }));
    expect(screen.getByText("red,blue")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("searchbox"), "x");
    expect(screen.getByText("Nenhuma etiqueta encontrada.")).toBeInTheDocument();
  });

  it("has no search below 8, an empty text and a way to manage them", () => {
    const { rerender } = renderSignedIn(<Labels data={labels.slice(1)} />);
    expect(screen.queryByRole("searchbox")).not.toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Ação Vermelho" })).toBeChecked();
    rerender(<Labels data={[]} />);
    expect(screen.getByText("Nenhuma etiqueta criada.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /^Gerenciar etiquetas/ })).toHaveAttribute(
      "href",
      "/configuracoes/funil#etiquetas",
    );
  });

  it("tries again after a failure", async () => {
    const refetch = vi.fn();
    renderSignedIn(<Labels failed refetch={refetch} />);
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(refetch).toHaveBeenCalledOnce();
    expect(screen.getByRole("group", { name: "Etiquetas (opcional)" })).toHaveFocus();
  });
});

function Several() {
  const [value, setValue] = useState<string[]>([]);
  return <MemberPicker several legend="Responsáveis" value={value} onChange={setValue} />;
}

function One() {
  const [value, setValue] = useState("membro-ana");
  return <MemberPicker legend="Responsável" value={value} onChange={setValue} />;
}

describe("MemberPicker", () => {
  it("lists every page of members with the person first", async () => {
    const others = Array.from({ length: 100 }, (_, index) => member(`m${index}`, `Membro ${String(index).padStart(3, "0")}`));
    serveMembers([...others, member("ana", "Ana Exemplo", true)]);
    renderSignedIn(<Several />);
    const boxes = await screen.findAllByRole("checkbox");
    expect(boxes).toHaveLength(101);
    expect(boxes[0]).toHaveAccessibleName("Ana Exemplo (você)");
    await userEvent.click(boxes[0]);
    await userEvent.click(boxes[1]);
    expect(boxes[0]).toBeChecked();
    expect(boxes[1]).toBeChecked();
  });

  it("chooses one", async () => {
    serveMembers();
    renderSignedIn(<One />);
    const group = await screen.findByRole("radiogroup", { name: "Responsável" });
    expect(within(group).getByRole("radio", { name: "Ana Exemplo (você)" })).toBeChecked();
    await userEvent.click(within(group).getByRole("radio", { name: "Caio Teste" }));
    expect(within(group).getByRole("radio", { name: "Caio Teste" })).toBeChecked();
  });

  it("recovers from a failure", async () => {
    server.use(http.get("*/api/members", () => HttpResponse.json({}, { status: 500 })));
    renderSignedIn(<Several />);
    const retry = await screen.findByRole("button", { name: "Tentar novamente" });
    serveMembers();
    await userEvent.click(retry);
    expect(await screen.findByRole("checkbox", { name: "Caio Teste" })).toBeInTheDocument();
  });
});
