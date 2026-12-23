import { SubmitButton } from "@/components/shared/submit-button";

export function UploadButton({ pending }: { pending: boolean }) {
  return (
    <div className="md:w-48">
      <SubmitButton pending={pending} pendingLabel="Lendo o arquivo…">
        Continuar
      </SubmitButton>
      <p role="status" className="sr-only">
        {pending && "Lendo o arquivo…"}
      </p>
    </div>
  );
}
