import { useState } from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { TagField } from "./tag-field";
import { toTags, type Tags } from "./tags";

function TagForm({
  initial = [],
  onSubmit,
  ...rules
}: {
  initial?: string[];
  onSubmit?: () => void;
  format?: (text: string) => string;
  problemOf?: (tags: Tags) => string | undefined;
}) {
  const [tags, setTags] = useState(toTags(initial));
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit?.();
      }}
    >
      <TagField label="Bairros" name="areas" value={tags} onChange={setTags} onBlur={() => {}} ref={null} {...rules} />
      <button type="submit">Salvar</button>
    </form>
  );
}

const field = () => screen.getByRole("textbox", { name: "Bairros" });
const addButton = () => screen.getByRole("button", { name: "Adicionar em Bairros" });
const items = () => screen.queryAllByRole("listitem").map((item) => item.firstElementChild?.textContent);

describe("TagField", () => {
  it("adds the trimmed tag with Enter, without sending the form", async () => {
    const onSubmit = vi.fn();
    render(<TagForm onSubmit={onSubmit} />);
    await userEvent.type(field(), "  Centro  {Enter}");
    expect(items()).toEqual(["Centro"]);
    expect(field()).toHaveValue("");
    expect(screen.getByRole("status")).toHaveTextContent("Centro: item adicionado.");
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("adds the trimmed tag with the button, without sending the form", async () => {
    const onSubmit = vi.fn();
    render(<TagForm initial={["Centro"]} onSubmit={onSubmit} />);
    await userEvent.type(field(), "  Jardim América  ");
    await userEvent.click(addButton());
    expect(items()).toEqual(["Centro", "Jardim América"]);
    expect(field()).toHaveValue("");
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("adds nothing from an empty draft", async () => {
    render(<TagForm />);
    await userEvent.click(addButton());
    await userEvent.type(field(), "   {Enter}");
    expect(items()).toEqual([]);
    expect(field()).toBeValid();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("refuses a repeated tag until the person types again", async () => {
    render(<TagForm initial={["Centro"]} />);
    await userEvent.type(field(), "centro{Enter}");
    expect(items()).toEqual(["Centro"]);
    expect(field()).toBeInvalid();
    expect(field()).toHaveAccessibleDescription("centro já está na lista.");
    await userEvent.type(field(), "s");
    expect(field()).toBeValid();
    expect(screen.queryByText("centro já está na lista.")).not.toBeInTheDocument();
  });

  it("removes only that item, announces it and gives the focus back to the field", async () => {
    render(<TagForm initial={["Centro", "Jardim América", "Setor Sul"]} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover Jardim América" }));
    expect(items()).toEqual(["Centro", "Setor Sul"]);
    expect(screen.getByRole("status")).toHaveTextContent("Jardim América: item removido.");
    expect(field()).toHaveFocus();
  });

  it("formats the tag before adding it", async () => {
    render(<TagForm format={(text) => text.toUpperCase()} />);
    await userEvent.type(field(), "go{Enter}");
    expect(items()).toEqual(["GO"]);
  });

  it("shows the problem found by problemOf and does not add the tag", async () => {
    render(<TagForm problemOf={({ draft }) => (draft.length < 3 ? "Use pelo menos 3 letras." : undefined)} />);
    await userEvent.type(field(), "ab{Enter}");
    expect(items()).toEqual([]);
    expect(field()).toHaveAccessibleDescription("Use pelo menos 3 letras.");
    await userEvent.type(field(), "c{Enter}");
    expect(items()).toEqual(["abc"]);
  });
});
