// Twice the size on the screen, for the sharp ones.
export const fitted = (width: number, height: number) => Math.min(192 / width, 256 / height);

/** Of a photo, or of an image inside a PDF: 4 bytes each, so 100 MB open. An A4 sheet scanned at 300 dpi has 9 million. */
export const maxPoints = 25_000_000;
