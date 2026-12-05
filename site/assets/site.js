// Runs in the head of every page before it is drawn: applies the chosen
// colour theme, marks the page as scripted so that controls which need
// JavaScript show, forwards playground links of the home page to the
// playground, and wires the theme button, the menus, the outline and the
// language switch. Without a choice the page follows the system setting.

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

  // The outline marks the section in view, shows the subsections of that
  // section when it is long, names it in the bar of narrow screens, keeps
  // it in view when the outline scrolls, and closes its panel when the
  // reader picks a section.
  function wireOutline(outline) {
    var links = outline.querySelectorAll(".toc a");
    var list = outline.querySelector(".toc");
    var now = outline.querySelector(".toc-now");
    var menu = outline.querySelector("details");
    var entries = [];
    for (var i = 0; i < links.length; i++) {
      var target = document.getElementById(decodeURIComponent(links[i].hash.slice(1)));
      if (target) {
        entries.push({ link: links[i], target: target });
      }
      links[i].addEventListener("click", function () {
        if (menu.open && window.getComputedStyle(menu.querySelector("summary")).display !== "none") {
          menu.open = false;
        }
      });
    }
    var current = null;
    function update() {
      var line = 96;
      var found = null;
      for (var i = 0; i < entries.length; i++) {
        if (entries[i].target.getBoundingClientRect().top <= line) {
          found = entries[i];
        }
      }
      if (found === current) {
        return;
      }
      if (current) {
        current.link.removeAttribute("aria-current");
      }
      var open = outline.querySelectorAll("li.current");
      for (var j = 0; j < open.length; j++) {
        open[j].classList.remove("current");
      }
      current = found;
      now.textContent = current ? current.link.textContent : "";
      if (!current) {
        return;
      }
      current.link.setAttribute("aria-current", "location");
      var item = current.link.closest("li");
      var section = item.parentElement.closest("li") || item;
      section.classList.add("current");
      reveal();
    }
    function reveal() {
      if (current && list.scrollHeight > list.clientHeight) {
        var top = current.link.getBoundingClientRect().top - list.getBoundingClientRect().top + list.scrollTop;
        if (top < list.scrollTop + 24 || top > list.scrollTop + list.clientHeight - 48) {
          list.scrollTop = top - list.clientHeight / 3;
        }
      }
    }
    menu.addEventListener("toggle", reveal);
    var pending = false;
    function schedule() {
      if (!pending) {
        pending = true;
        window.requestAnimationFrame(function () {
          pending = false;
          update();
        });
      }
    }
    window.addEventListener("scroll", schedule, { passive: true });
    window.addEventListener("resize", schedule);
    update();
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
    var menus = document.querySelectorAll("details.fold");
    for (var i = 0; i < menus.length; i++) {
      wireMenu(menus[i]);
    }
    wireLanguages();
    var outline = document.querySelector(".outline");
    if (outline) {
      wireOutline(outline);
    }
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
