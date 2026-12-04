// Runs in the head of every page before it is drawn: applies the chosen
// colour theme, marks the page as scripted so that controls which need
// JavaScript show, forwards playground links of the home page to the
// playground, and wires the theme button. Without a choice the page
// follows the system setting.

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

  function stored() {
    try {
      return window.localStorage.getItem(key);
    } catch (error) {
      return null;
    }
  }

  function current() {
    return root.dataset.theme || (query.matches ? "dark" : "light");
  }

  var chosen = stored();
  if (chosen === "light" || chosen === "dark") {
    root.dataset.theme = chosen;
  }

  function label(button) {
    var other = current() === "dark" ? "light" : "dark";
    button.setAttribute("aria-label", "Switch to " + other + " theme");
    button.title = "Switch to " + other + " theme";
  }

  document.addEventListener("DOMContentLoaded", function () {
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
      try {
        window.localStorage.setItem(key, next);
      } catch (error) {
        // The choice lasts for this page view only.
      }
      label(button);
      document.dispatchEvent(new CustomEvent("themechange"));
    });
  });
})();
