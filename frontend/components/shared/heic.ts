// The photo of an iPhone. Some browsers give no type, so the name counts too.
export const isHeic = ({ name, type }: File) => /hei[cf]/.test(type) || /\.hei[cf]$/i.test(name);

export const heicRefused = (many = "Fotos", one = "foto") =>
  `${many} HEIC ainda não são aceitas. Envie em JPG, ou tire um print da ${one} e envie o print.`;

// A screenshot cuts the page and loses the small print: not for a contract or an identity document.
export const heicDocumentRefused =
  "Fotos HEIC ainda não são aceitas. Envie o documento em PDF, ou a foto em JPG. No iPhone, o app Notas escaneia em PDF.";
