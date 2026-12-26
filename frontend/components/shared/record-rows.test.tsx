import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { OpenAllButton, OpenBlocks, RecordRows, RowGroup } from "./record-rows";
import { RecordSection } from "./record-section";

describe("RecordRows placed by the page", () => {
  it("opens every row by the button the page puts, and leaves an open block as it is", async () => {
    render(
      <RecordRows placesButton>
        <OpenBlocks>
          <RecordSection id="abertos" title="Abertos">
            Sempre à vista
          </RecordSection>
        </OpenBlocks>
        <OpenAllButton />
        <RowGroup>
          <RecordSection id="fechados" title="Fechados" summary="1">
            Guardado
          </RecordSection>
        </RowGroup>
      </RecordRows>,
    );

    expect(screen.getByText("Sempre à vista")).toBeVisible();
    expect(screen.getByText("Guardado")).not.toBeVisible();
    expect(screen.getAllByRole("button", { expanded: false })).toHaveLength(1);

    await userEvent.click(screen.getByRole("button", { name: "Abrir tudo" }));

    expect(screen.getByText("Guardado")).toBeVisible();
    expect(screen.getByRole("button", { name: "Fechar tudo" })).toBeVisible();
  });
});
