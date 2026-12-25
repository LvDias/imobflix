import { Value, Values } from "@/components/shared/values";

export type FieldRow = { label: string; value: React.ReactNode; wide?: boolean };

const isFilled = ({ value }: FieldRow) => value !== null && value !== undefined && value !== false && value !== "";
// "CEP" and "IPTU" stay as they are.
const inSentence = (label: string) => (/^\p{Lu}{2}/u.test(label) ? label : label.charAt(0).toLowerCase() + label.slice(1));

/** What is filled, and the names of the rest in one line. */
export function FilledValues({ rows }: { rows: (FieldRow | false)[] }) {
  const all = rows.filter((row) => row !== false);
  const filled = all.filter(isFilled);
  const empty = all.filter((row) => !isFilled(row));
  if (filled.length === 0) return <p className="text-sm text-muted-foreground">Nada informado.</p>;
  return (
    <>
      <Values>
        {filled.map(({ label, value, wide }) => (
          <Value key={label} label={label} wide={wide}>
            {value}
          </Value>
        ))}
      </Values>
      {empty.length > 0 && (
        <p className="text-sm text-muted-foreground">Não informado: {empty.map(({ label }) => inSentence(label)).join(", ")}.</p>
      )}
    </>
  );
}
