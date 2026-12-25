// Under `data-corner`, only the number, on the corner of the icon: the label alone already fills the place.
export function MenuCount({ count }: { count: number | undefined }) {
  if (!count) return null;
  return (
    <>
      <span
        aria-hidden
        className="tabular-nums in-data-corner:absolute in-data-corner:top-1 in-data-corner:left-[calc(50%+0.75rem)] in-data-corner:font-semibold in-data-corner:large-text:right-0 in-data-corner:large-text:left-auto"
      >
        <span className="in-data-corner:hidden"> (</span>
        {count}
        <span className="in-data-corner:hidden">)</span>
      </span>
      <span className="sr-only">, {count} para ver</span>
    </>
  );
}
