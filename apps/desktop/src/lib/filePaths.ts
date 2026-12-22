// Finds file locations in a model's answer ("Notion/Personal/Elementos de Derecho/Patentes.md",
// "~/notes/todo.md", "C:\Users\me\a.txt", "src/app.ts:42") so the chat can draw them as pills.
// Folder names have spaces, so in running text it's strict about where a path starts, to avoid
// swallowing words around it; inside code, italics, quotes… the edges are known.

export type FilePath = {
  /** As the model wrote it, without the line number. */
  path: string;
  /** ":42" or "" */
  line: string;
  name: string;
  /** The folders, without the root mark. */
  dirs: string[];
};

/** Extensions a relative path needs ("and/or v1.2" isn't a file). Absolute paths take any. */
const EXTS = new Set(
  (
    "md mdx markdown txt text rtf pdf doc docx odt pages epub tex bib csv tsv xls xlsx ods numbers ppt pptx odp key html htm css scss less " +
    "js jsx mjs cjs ts tsx json jsonl json5 yaml yml toml ini conf cfg env lock xml svg png jpg jpeg gif webp heic bmp tiff ico icns psd ai sketch fig " +
    "mp3 wav m4a flac ogg mp4 mov mkv webm avi srt vtt py ipynb rs go java kt kts swift c h cc cpp hpp cs rb php pl lua r sql db sqlite sqlite3 " +
    "sh bash zsh fish ps1 bat cmd vue svelte astro dart ex exs hs scala clj zip tar gz tgz 7z rar dmg exe msi deb rpm appimage iso log bak patch diff eml ics vcf canvas base plist gradle dockerfile"
  ).split(" "),
);

/** "Next.js/Node.js" are names, not files. */
const TECH = /^(node|next|nuxt|vue|react|three|d3|express|nest|discord|chart|alpine|ember|backbone|moment|deno)\.js$/i;

const END = /\.([A-Za-z0-9]{1,10})(:\d+(?::\d+)?)?/g;
const ROOT = /^(~?[\\/]|[A-Za-z]:[\\/]|\.{1,2}[\\/])/;

const isWord = (c: string | undefined) => !!c && /[\p{L}\p{N}_]/u.test(c);

/** Whether `s` as a whole is the location of a file. `loose`: the edges are known (code, italics…). */
export function asPath(s: string, loose = true): FilePath | null {
  let line = "";
  let p = s.replace(/^file:\/\/(?=\/)/, "");
  if (p !== s) {
    try {
      p = decodeURIComponent(p);
    } catch {
      /* keep it as it is */
    }
  }
  const ln = /(\.[A-Za-z0-9]{1,10})(:\d+(?::\d+)?)$/.exec(p);
  if (ln) {
    line = ln[2];
    p = p.slice(0, -line.length);
  }
  if (!p || p.length > 400 || p !== p.trim() || /[\n\r\t*?"<>|`]/.test(p)) return null;
  const root = ROOT.exec(p)?.[0] ?? "";
  const rest = p.slice(root.length);
  if (rest.includes(":")) return null;
  // Backslashes only separate folders in Windows paths.
  const win = root.includes("\\") || /^[A-Za-z]:/.test(root);
  const parts = rest.split(win ? /[\\/]/ : "/");
  if (!win && rest.includes("\\")) return null;
  if (parts.some((x) => !x || x !== x.trim())) return null;
  const name = parts[parts.length - 1];
  const ext = /\.([A-Za-z0-9]{1,10})$/.exec(name)?.[1] ?? "";
  if (!/[A-Za-z]/.test(ext)) return null;
  const relative = !root || root.startsWith(".");
  if (relative && !EXTS.has(ext.toLowerCase())) return null;
  if (!root) {
    if (parts.length < 2) return null;
    // A site without https:// ("example.com/page.html") or two product names.
    if (/^[\w-]+(\.[\w-]+)*\.[A-Za-z]{2,}$/.test(parts[0]) || TECH.test(name)) return null;
    // "Run src/app.ts": with spaces, the first folder has to look like a name.
    if (/\s/.test(parts[0]) && (!loose || !/^[\p{Lu}\p{N}]/u.test(parts[0]) || parts[0].split(/\s+/).length > 8)) return null;
  }
  if (!loose && parts.some((x) => /[,;()[\]{}]/.test(x) || (/\s/.test(x) && !/^[\p{Lu}\p{N}]/u.test(x)))) return null;
  // "1/2 Something.md" is a fraction, not a folder.
  if (!root && !loose && parts.slice(0, -1).every((x) => /^\d+$/.test(x))) return null;
  return { path: p, line, name, dirs: parts.slice(0, -1) };
}

export type Found = { start: number; end: number; file: FilePath };

/** The first file location in `text` from `from` on. */
export function findPath(text: string, from = 0): Found | null {
  if (!text.includes("/") && !text.includes("\\")) return null;
  END.lastIndex = from;
  let m: RegExpExecArray | null;
  while ((m = END.exec(text))) {
    const end = m.index + m[0].length;
    const next = text[end];
    // The name goes on ("app.test.ts", "a.b/c") or it's the middle of a word.
    if (isWord(next) || next === "/" || next === "\\" || next === "-" || (next === "." && isWord(text[end + 1]))) {
      END.lastIndex = m.index + 1;
      continue;
    }
    // Where it can begin at the earliest: after a line break, a quote, a bracket, a comma or ": ".
    let lo = Math.max(from, end - 400);
    let edge = lo === from && from === 0;
    for (let i = m.index - 1; i >= lo; i--) {
      if (/[\n\r\t"“”«»‘’'`()[\]{}<>|,;*?]/.test(text[i]) || (text[i] === ":" && /\s/.test(text[i + 1] ?? ""))) {
        lo = i + 1;
        edge = /["“«‘'([{:]/.test(text[i]);
        break;
      }
    }
    // At the start of the text the edge is only sure when the path is all there is, and long
    // enough not to be a sentence ("Open Notes/a.md").
    if (lo === 0) edge = end === text.trimEnd().replace(/[.,;:!?]+$/, "").length && text.slice(0, end).split("/").length > 2;
    for (let s = lo; s < m.index; s++) {
      if (/\s/.test(text[s])) continue;
      const first = !text.slice(lo, s).trim();
      if (!first && !/\s/.test(text[s - 1])) continue;
      // Straight after a letter or a slash it's part of something else (a URL).
      if (s > 0 && s === from && /[\w/:\\]/.test(text[s - 1])) continue;
      const file = asPath(text.slice(s, end), first && edge);
      if (file) return { start: s, end, file };
    }
  }
  return null;
}
