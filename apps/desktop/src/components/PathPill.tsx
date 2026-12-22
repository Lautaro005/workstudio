// The location of a file in an answer, as a pill: the kind of file, its name and the last folders.
// The whole path is in the tooltip, and a click copies it.
import { useState } from "react";
import { Check, FileCode2, FileIc, FilePdf, FileText, ImageIc, Table } from "./icons";
import type { FilePath } from "../lib/filePaths";
import { useT } from "../lib/i18n";
import { useStore } from "../lib/store";

const KINDS: [RegExp, typeof FileIc][] = [
  [/\.(md|mdx|markdown|txt|text|rtf|docx?|odt|pages|epub|tex|log)$/i, FileText],
  [/\.pdf$/i, FilePdf],
  [/\.(png|jpe?g|gif|webp|heic|bmp|tiff|ico|icns|svg|psd|ai|sketch|fig)$/i, ImageIc],
  [/\.(csv|tsv|xlsx?|ods|numbers|db|sqlite3?|base)$/i, Table],
  [/\.(html?|s?css|less|[mc]?jsx?|tsx?|json[l5]?|ya?ml|toml|ini|conf|cfg|env|xml|py|ipynb|rs|go|java|kts?|swift|c|h|cc|cpp|hpp|cs|rb|php|pl|lua|r|sql|sh|bash|zsh|fish|ps1|bat|cmd|vue|svelte|astro|dart|exs?|hs|scala|clj|patch|diff)$/i, FileCode2],
];

export function PathPill({ file }: { file: FilePath }) {
  const t = useT();
  const toast = useStore((s) => s.toast);
  const [ok, setOk] = useState(false);
  const I = KINDS.find(([re]) => re.test(file.name))?.[1] ?? FileIc;
  const full = file.path + file.line;
  const dirs = file.dirs.slice(-2);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(file.path);
      setOk(true);
      setTimeout(() => setOk(false), 1300);
    } catch {
      toast(t("No pude copiar al portapapeles"), "error");
    }
  };
  return (
    <button type="button" className={`path-pill ${ok ? "ok" : ""}`} onClick={copy} title={`${full}\n${t("Clic para copiar la ruta")}`} aria-label={`${full}. ${t("Clic para copiar la ruta")}`}>
      {ok ? <Check /> : <I />}
      <b>
        {file.name}
        {file.line}
      </b>
      {dirs.length > 0 && (
        <span>
          {file.dirs.length > dirs.length ? "… / " : ""}
          {dirs.join(" / ")}
        </span>
      )}
    </button>
  );
}
