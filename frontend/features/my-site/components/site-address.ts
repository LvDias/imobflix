// Only for what is drawn after a reading, which never happens in the server.
export const siteAddress = (address: string) => `${window.location.host}/corretor/${address}`;
export const siteLink = (address: string) => `${window.location.origin}/corretor/${address}`;
