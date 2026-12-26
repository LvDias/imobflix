import type { Chart } from "../catalog";

const [one, two, three] = ["var(--chart-1)", "var(--chart-2)", "var(--chart-3)"];
const months = "4,34 22,24 40,28 58,14 76,18 92,6";

const drawings: Record<Chart | "columns", React.ReactNode> = {
  number: (
    <text x={48} y={31} textAnchor="middle" fontSize={30} fontWeight={600} fill="currentColor">
      12
    </text>
  ),
  bar: [84, 58, 34].map((width, index) => <rect key={width} x={4} y={3 + index * 13} width={width} height={8} rx={2} fill={index ? one : two} />),
  columns: [16, 24, 19, 34, 28].map((height, index) => (
    <rect key={height} x={6 + index * 18} y={38 - height} width={12} height={height} rx={2} fill={index === 3 ? two : one} />
  )),
  line: <polyline points={months} fill="none" stroke={two} strokeWidth={3} strokeLinecap="round" strokeLinejoin="round" />,
  area: (
    <>
      <polygon points={`4,38 ${months} 92,38`} fill={two} fillOpacity={0.35} />
      <polyline points={months} fill="none" stroke={two} strokeWidth={3} strokeLinecap="round" strokeLinejoin="round" />
    </>
  ),
  donut: [
    [50, 0, two],
    [30, 50, one],
    [20, 80, three],
  ].map(([size, start, color]) => (
    <circle
      key={start}
      cx={48}
      cy={20}
      r={14}
      pathLength={100}
      fill="none"
      stroke={String(color)}
      strokeWidth={8}
      strokeDasharray={`${Number(size) - 2} 100`}
      strokeDashoffset={-Number(start)}
      transform="rotate(-90 48 20)"
    />
  )),
  table: [0, 1, 2].map((row) => (
    <g key={row} fill={row ? "currentColor" : two} fillOpacity={row ? 0.6 : 1}>
      <rect x={4} y={5 + row * 12} width={46} height={5} rx={1} />
      <rect x={66} y={5 + row * 12} width={26} height={5} rx={1} />
    </g>
  )),
};

/** How each way to show a card looks like, with made-up numbers. The name beside it is what is said. */
export function ChartExample({ chart, isByMonth }: { chart: Chart; isByMonth: boolean }) {
  return (
    <svg aria-hidden viewBox="0 0 96 40" className="h-auto w-full max-w-32">
      {drawings[chart === "bar" && isByMonth ? "columns" : chart]}
    </svg>
  );
}
