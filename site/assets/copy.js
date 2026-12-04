// Copy buttons: `data-copy` copies its own value, `data-copy-from` the
// text of the element with that id. An icon button confirms an action in
// its tooltip and to assistive technology.

let region = null;

/** Reads `message` out to assistive technology. */
export function announce(message) {
  if (!region) {
    region = document.createElement("p");
    region.className = "sr";
    region.setAttribute("role", "status");
    document.body.append(region);
  }
  region.textContent = "";
  setTimeout(() => {
    region.textContent = message;
  }, 50);
}

/** Shows `message` in the tooltip of `button` for a moment. */
export function confirm(button, message) {
  const label = button.getAttribute("aria-label");
  button.dataset.tip = message;
  button.dataset.done = "";
  announce(message);
  clearTimeout(Number(button.dataset.timer));
  button.dataset.timer = String(
    setTimeout(() => {
      button.dataset.tip = label;
      delete button.dataset.done;
    }, 1800),
  );
}

/** Copies `text`; resolves to whether the clipboard took it. */
export async function copy(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

for (const button of document.querySelectorAll("button[data-copy], button[data-copy-from]")) {
  button.addEventListener("click", async () => {
    const from = button.dataset.copyFrom;
    const done = await copy(from ? document.getElementById(from).textContent : button.dataset.copy);
    confirm(button, done ? "Copied" : "Copying failed; select the text instead");
  });
}
