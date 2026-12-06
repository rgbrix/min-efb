/**
 * Simpel adgangsport. Den er ikke rigtig sikkerhed (koden og data er offentlige),
 * men markerer, at appen er privat. Slås til ved at sætte repo-variablen PASSWORD_SHA256
 * (sha-256 i hex af adgangskoden). Uden variablen vises ingen port.
 */
const HASH = (import.meta.env.VITE_PASSWORD_SHA256 as string | undefined)?.trim().toLowerCase() || "";
const KEY = "efb-gate";

async function sha256(s: string): Promise<string> {
  const buf = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(s));
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

export function initGate(): Promise<void> {
  if (!HASH || localStorage.getItem(KEY) === HASH) return Promise.resolve();
  const gate = document.getElementById("gate")!;
  const form = document.getElementById("gateForm") as HTMLFormElement;
  const pw = document.getElementById("gatePw") as HTMLInputElement;
  const err = document.getElementById("gateErr")!;
  gate.hidden = false;
  pw.focus();
  return new Promise((resolve) => {
    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      if ((await sha256(pw.value)) === HASH) {
        localStorage.setItem(KEY, HASH);
        gate.hidden = true;
        resolve();
      } else {
        err.hidden = false;
      }
    });
  });
}
