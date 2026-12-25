// The photo of an iPhone. Some browsers give no type, so the name counts too.
export const isHeic = ({ name, type }: File) => /hei[cf]/.test(type) || /\.hei[cf]$/i.test(name);

export const heicRefused = (many = "Fotos", one = "foto") =>
  `${many} HEIC ainda não são aceitas. Envie em JPG, ou tire um print da ${one} e envie o print.`;
