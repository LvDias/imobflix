import { FormField } from "@/components/shared/form-field";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import type { Book } from "../api/use-books";

export const bookKinds = { business: "Empresa (PJ)", personal: "Pessoal (PF)" };

export const bookLabel = ({ name, kind }: Book) => `${name} · ${bookKinds[kind]}`;

export function BookPicker({
  label = "Livro",
  books,
  book,
  withKind = true,
  onChange,
}: {
  label?: string;
  books: Book[];
  book: Book;
  withKind?: boolean;
  onChange: (id: string) => void;
}) {
  const text = (option: Book) => (withKind ? bookLabel(option) : option.name);
  if (books.length === 1) {
    return (
      <p className="text-base wrap-anywhere md:flex md:min-h-9 md:items-center md:gap-1 md:text-sm">
        <span className="font-semibold">{label}:</span> {text(book)}
      </p>
    );
  }
  return (
    <FormField label={label}>
      {(control) => (
        <NativeSelect {...control} value={book.id} onChange={(event) => onChange(event.target.value)}>
          {books.map((option) => (
            <NativeSelectOption key={option.id} value={option.id}>
              {text(option)}
            </NativeSelectOption>
          ))}
        </NativeSelect>
      )}
    </FormField>
  );
}
