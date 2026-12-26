import { act, screen, waitFor } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { expect, it } from "vitest";
import { PropertyAreas } from "@/features/properties/shared/components/property-areas";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import { LateRentsCount } from "./late-rents-count";

const reader = ["customer:read", "customer:document", "property:read"];

function open(permissions: string[], hasMonths: boolean) {
  const asked: string[] = [];
  server.use(
    http.get("*/api/properties/rental-month-notices", ({ request }) => {
      asked.push(new URL(request.url).search);
      return HttpResponse.json({ data: [], meta: { page: 1, per_page: 5, total: 2 } });
    }),
  );
  renderSignedIn(
    <>
      <PropertyAreas active="properties" lateRents={<LateRentsCount />} />
      <p>
        Menu
        <LateRentsCount />
      </p>
    </>,
    permissions,
    "individual",
    true,
    true,
    hasMonths,
  );
  return asked;
}

it("tells how many rents are late in the menu and in their part of Imóveis, with one reading", async () => {
  const asked = open(reader, true);
  await waitFor(() => expect(screen.getByText("Menu")).toHaveTextContent("Menu (2), 2 para ver"));
  expect(screen.getAllByRole("link").map(({ textContent }) => textContent)).toEqual([
    "Imóveis",
    "Aluguéis do mês (2), 2 para ver",
    "Empreendimentos",
  ]);
  expect(asked).toEqual(["?kind=late&per_page=5"]);
});

it.each([
  ["the months turned off", reader, false],
  ["no access to the documents", ["customer:read", "property:read"], true],
])("asks for nothing with %s", async (_, permissions, hasMonths) => {
  const asked = open(permissions, hasMonths);
  await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
  expect(screen.getByText("Menu")).toHaveTextContent(/^Menu$/);
  expect(asked).toEqual([]);
});
