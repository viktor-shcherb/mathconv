// Copy buttons: `data-copy` copies its own value, `data-copy-from` the
// text of the element with that id.

/** Copies `text` and shows the outcome on `button` for a moment. */
export async function copyText(button, text) {
  const label = button.dataset.label ?? button.textContent;
  button.dataset.label = label;
  try {
    await navigator.clipboard.writeText(text);
    button.textContent = "copied";
  } catch {
    button.textContent = "copy failed";
  }
  setTimeout(() => {
    button.textContent = label;
  }, 1500);
}

for (const button of document.querySelectorAll("button[data-copy], button[data-copy-from]")) {
  button.addEventListener("click", () => {
    const from = button.dataset.copyFrom;
    copyText(button, from ? document.getElementById(from).textContent : button.dataset.copy);
  });
}
