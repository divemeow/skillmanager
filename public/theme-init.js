(function () {
  try {
    var pref = localStorage.getItem("sm.theme") || "system";
    var dark =
      pref === "dark" ||
      (pref !== "light" &&
        window.matchMedia &&
        window.matchMedia("(prefers-color-scheme: dark)").matches);
    var root = document.documentElement;
    root.dataset.theme = dark ? "dark" : "light";
    root.style.colorScheme = dark ? "dark" : "light";
  } catch (_) {
    /* localStorage can be unavailable; default light theme */
  }
})();
