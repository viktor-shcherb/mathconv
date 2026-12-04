// Runs in the head of every page before it is drawn: applies the chosen
// colour theme, marks the page as scripted so that controls which need
// JavaScript show, forwards playground links of the home page to the
// playground, and wires the theme button, the menus and the language
// switch. Without a choice the page follows the system setting.

(function () {
  "use strict";
  var key = "mathconv-theme";
  var root = document.documentElement;
  var query = window.matchMedia("(prefers-color-scheme: dark)");

  // A playground state in the fragment of the home page belongs to the
  // playground.
  if (root.dataset.page === "home" && window.location.hash.indexOf("#s=") === 0) {
    window.location.replace("playground/" + window.location.hash);
  }

  root.classList.add("js");

  function stored(name) {
    try {
      return window.localStorage.getItem(name);
    } catch (error) {
      return null;
    }
  }

  function current() {
    return root.dataset.theme || (query.matches ? "dark" : "light");
  }

  function store(name, value) {
    try {
      window.localStorage.setItem(name, value);
    } catch (error) {
      // The choice lasts for this page view only.
    }
  }

  var chosen = stored(key);
  if (chosen === "light" || chosen === "dark") {
    root.dataset.theme = chosen;
  }

  function label(button) {
    var other = current() === "dark" ? "light" : "dark";
    button.setAttribute("aria-label", "Switch to " + other + " theme");
    button.title = "Switch to " + other + " theme";
  }

  // The header menu and the version menus close with Escape and when the
  // reader clicks elsewhere, like the menus of an application.
  function wireMenu(menu) {
    var summary = menu.querySelector("summary");
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && menu.open && window.getComputedStyle(summary).display !== "none") {
        menu.open = false;
        summary.focus();
      }
    });
    document.addEventListener("click", function (event) {
      if (menu.open && !menu.contains(event.target) && window.getComputedStyle(summary).display !== "none") {
        menu.open = false;
      }
    });
  }

  // The language of the code samples is remembered across visits.
  function wireLanguages() {
    var languageKey = "mathconv-language";
    var radios = document.querySelectorAll('input[name="lang"]');
    var saved = stored(languageKey);
    for (var i = 0; i < radios.length; i++) {
      if (radios[i].id === "lang-" + saved) {
        radios[i].checked = true;
      }
      radios[i].addEventListener("change", function (event) {
        store(languageKey, event.target.id.replace("lang-", ""));
      });
    }
  }

  document.addEventListener("DOMContentLoaded", function () {
    var menus = document.querySelectorAll("details.menu, details.versions");
    for (var i = 0; i < menus.length; i++) {
      wireMenu(menus[i]);
    }
    wireLanguages();
    var button = document.getElementById("theme");
    if (!button) {
      return;
    }
    label(button);
    query.addEventListener("change", function () {
      label(button);
    });
    button.addEventListener("click", function () {
      var next = current() === "dark" ? "light" : "dark";
      root.dataset.theme = next;
      store(key, next);
      label(button);
      document.dispatchEvent(new CustomEvent("themechange"));
    });
  });
})();
