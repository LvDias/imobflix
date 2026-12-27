import { addressLines, type FullAddress as Address } from "../text";

// One drawing for both sides: who captured confirms the same lines that the other broker reads.
export function FullAddress({ address, ref }: { address: Address; ref?: React.Ref<HTMLElement> }) {
  return (
    <address ref={ref} tabIndex={-1} className="text-sm not-italic wrap-anywhere tabular-nums">
      {addressLines(address).map((line) => (
        <span key={line} className="block">
          {line}
        </span>
      ))}
    </address>
  );
}
