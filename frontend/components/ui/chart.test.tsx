import { renderToString } from "react-dom/server";
import { Bar, BarChart } from "recharts";
import { expect, it } from "vitest";
import { ChartContainer } from "./chart";

it("draws nothing before it measures its place, so that it is never wider than a narrow phone", () => {
  // On the server no effect runs: it is what the browser paints first.
  const first = renderToString(
    <ChartContainer config={{}}>
      <BarChart data={[{ value: 1 }]}>
        <Bar dataKey="value" />
      </BarChart>
    </ChartContainer>,
  );
  expect(first).toContain("recharts-responsive-container");
  expect(first).not.toContain("recharts-wrapper");
});
