// Saving text to a file the user picks and opening a page in the browser (used by the artifacts'
// downloads and by Share chat).
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { call, inTauri } from "./api";
import { tt } from "./i18n";
import { useStore } from "./store";

export const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

export async function saveAs(name: string, content: string) {
  const { toast } = useStore.getState();
  if (!inTauri) {
    const url = URL.createObjectURL(new Blob([content], { type: "text/plain" }));
    const el = document.createElement("a");
    el.href = url;
    el.download = name;
    el.click();
    URL.revokeObjectURL(url);
    return;
  }
  try {
    const path = await saveDialog({ defaultPath: name });
    if (!path) return;
    await call("artifact_save", { path, content });
    toast(tt("Guardado en {path}", { path }), "success");
  } catch (e) {
    toast(String(e), "error");
  }
}

/** Opens a page with the system's browser. */
export async function openPage(name: string, html: string) {
  const { toast } = useStore.getState();
  if (!inTauri) {
    const w = window.open(URL.createObjectURL(new Blob([html], { type: "text/html" })), "_blank");
    if (!w) toast(tt("El navegador bloqueó la ventana"), "error");
    return;
  }
  try {
    await call("artifact_open", { name, content: html });
  } catch (e) {
    toast(String(e), "error");
  }
}
