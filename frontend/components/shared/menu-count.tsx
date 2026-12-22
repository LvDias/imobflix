export function MenuCount({ count }: { count: number | undefined }) {
  if (!count) return null;
  return (
    <>
      <span aria-hidden className="tabular-nums">
        {" "}
        ({count})
      </span>
      <span className="sr-only">, {count} para ver</span>
    </>
  );
}
