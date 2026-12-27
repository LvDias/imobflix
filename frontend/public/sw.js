// The reminders that arrive with the site closed. It never answers a request nor keeps a page.
self.addEventListener("push", (event) => {
  // iOS drops the permission of a push that shows nothing.
  const body = event.data?.text() || "Você tem um compromisso daqui a pouco";
  event.waitUntil(self.registration.showNotification("Imobflix", { body, icon: "/icon1.png", lang: "pt-BR" }));
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil(
    self.clients.matchAll({ type: "window" }).then((tabs) => {
      const open = tabs.find((tab) => new URL(tab.url).pathname === "/agenda");
      // Any other tab may have something half written: it stays as it is.
      return open ? open.focus() : self.clients.openWindow("/agenda?ver=follow-ups");
    }),
  );
});
