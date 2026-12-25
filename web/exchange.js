// Tracks on their way in and out of the page: links and texts by the clipboard, files by a dialog or
// dropped onto the page. What comes in waits here until the wasm asks for it (src/exchange.rs).
let given;

/** What came in since the last call. */
export function take() {
  const text = given;
  given = undefined;
  return text;
}

async function read(file) {
  // The game says itself what is wrong with a file; one of this size is not worth reading.
  if (file) given = file.size > 2_000_000 ? "x".repeat(2_000_001) : await file.text();
}

export function copy(text) {
  // Without permission the player copies it by hand.
  const byHand = () => prompt("Copy the link:", text);
  if (navigator.clipboard) navigator.clipboard.writeText(text).catch(byHand);
  else setTimeout(byHand);
}

export function save(name, text) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 10_000);
}

export function open() {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = ".json,.txt";
  input.onchange = () => read(input.files[0]);
  input.click();
}

export function ask() {
  // After the click is over, so that no key or button stays down in the game.
  setTimeout(() => {
    given = prompt("Paste the link or the text of a track:") ?? undefined;
  });
}

addEventListener("dragover", (event) => event.preventDefault());
addEventListener("drop", (event) => {
  event.preventDefault();
  const [file] = event.dataTransfer.files;
  if (file) read(file);
  else given = event.dataTransfer.getData("text");
});
// A link to another track, opened in the same tab, changes only what stands behind the `#`.
addEventListener("hashchange", () => location.reload());
