"use strict";
const { core: { invoke }, event: { listen } } = window.__TAURI__;
const { theme = "" } = JSON.parse(localStorage.app ?? "{}");
document.documentElement.style.colorScheme = theme;

/** Paragraphs are separated by an empty line; the first one is the headline. */
async function render() {
  const messages = await invoke("messages");
  document.getElementById("messages").replaceChildren(...messages.map((text) => {
    const box = document.createElement("article");
    box.append(...text.split("\n\n").map((paragraph, i) => {
      const line = document.createElement(i ? "p" : "h2");
      line.textContent = paragraph;
      line.dir = "auto";
      return line;
    }));
    return box;
  }));
  await document.fonts.ready;
  invoke("show_message", { height: document.querySelector("main").offsetHeight + 16 });
}

const close = (open) => invoke("close_message", { open });
document.getElementById("open").onclick = () => close(true);
document.getElementById("close").onclick = () => close(false);
document.onkeydown = ({ key }) => key === "Escape" && close(false);
document.addEventListener("contextmenu", (event) => event.preventDefault());

listen("message", render);
render();
