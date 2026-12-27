// Twice the size on the screen, for the sharp ones.
export const fitted = (width: number, height: number) => Math.min(192 / width, 256 / height);
